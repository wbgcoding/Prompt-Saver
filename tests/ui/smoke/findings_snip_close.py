"""Findings suite, screenshot editor part two: closing, saving a file, text recognition of a file and the live copy."""
from .arprobe import make_ar_probe
from .findings_snip_common import BA_COMMON, BA_SEED


def run(browser, tmp):
    failed = 0
    ar_probe = make_ar_probe(browser, tmp)

    failed += ar_probe('bz980a', 'screenshot editor: Close, Escape and the header X keep the edited image on the clipboard after the question, Enter never closes', 'index', '1000x780', BA_SEED, BA_COMMON + r"""
    // 980: the bar is Save as, Keep as tile, New screenshot, Copy and close.
    if (!(await baOpen('C:/shots/first.png'))) { errs.push('980: the editor did not open'); }
    else {
      RESULTS.save_screenshot_now = () => 'C:/shots/saved.png';
      RESULTS.delete_screenshot_file = () => true;
      const bar = document.getElementById('snip-edit-saveas').parentElement;
      const ids = [...bar.querySelectorAll('[id]')].map((e) => e.id);
      const want = ['snip-edit-saveas', 'snip-edit-keep', 'snip-edit-retry', 'snip-edit-apply'];
      const got = want.map((id) => ids.indexOf(id));
      if (got.some((i, k) => i < 0 || (k && i <= got[k - 1]))) errs.push('980: the bar reads ' + ids.join() + ', expected ' + want.join());
      if (document.getElementById('snip-edit-cancel')) errs.push('980: the Cancel button is still there');
      for (const gone of ['snip-edit-copy', 'snip-edit-save', 'snip-edit-ocr']) if (document.getElementById(gone)) errs.push('980: ' + gone + ' is still in the bar');
      if (document.getElementById('snip-modal')) errs.push('980: the screenshot dialog is still in the page');
      const apply = document.getElementById('snip-edit-apply');
      if (apply.textContent.trim() !== 'Copy and close' || !apply.classList.contains('primary-btn')) errs.push('980: the primary button reads ' + JSON.stringify(apply.textContent));
      // an untouched Close leaves the clipboard and the saved file alone
      window.__SMOKE_ARGS__.length = 0;
      apply.click(); await sleep(400);
      if (!document.getElementById('snip-edit').classList.contains('hidden')) errs.push('980: Close did not close the editor');
      if (callsFor('copy_image_data').length || callsFor('save_screenshot_now').length || callsFor('delete_screenshot_file').length) errs.push('980: an untouched Close touched the clipboard or the files');
      // each way to close, after an edit
      for (const how of ['apply', 'x', 'escape']) {
        window.__FIRE__('snip-captured', { data_url: captureFixture(), path: 'C:/shots/' + how + '.png', name: how + '.png' });
        await sleep(400);
        await baTool('pen'); await baDrag(20, 20, 90, 70);
        window.__SMOKE_ARGS__.length = 0;
        if (how === 'apply') apply.click();
        else if (how === 'x') document.getElementById('snip-edit-close').click();
        else if (how === 'escape') { baKey('Escape'); await sleep(100); baKey('Escape'); } // the first one only deselects the just-drawn shape
        await until(() => visible(document.getElementById('confirm-modal')), 30);
        if (!visible(document.getElementById('confirm-modal'))) errs.push('980: ' + how + ' closed an edited shot without asking');
        else document.getElementById('confirm-alt').click(); // Don't save: the clipboard still gets the edit
        await sleep(500);
        if (!document.getElementById('snip-edit').classList.contains('hidden')) errs.push('980: ' + how + ' did not close the editor');
        const c = callsFor('copy_image_data');
        if (c.length !== 1) errs.push('980: ' + how + ' made ' + c.length + ' clipboard copies, expected 1');
        else {
          const im = await pixelsOf(c[0].dataUrl);
          const inked = [0, 1, 2, 3, 4, 5].some((k) => !near(im.px(20 + k * 12, 20 + k * 8), BGC, 6));
          if (!inked) errs.push('980: ' + how + ' copied the image without the stroke');
        }
        if (callsFor('save_screenshot_now').length) errs.push('980: ' + how + ' with Don\'t save wrote the folder file');
      }
      // Enter never closes the editor, edited or not.
      window.__FIRE__('snip-captured', { data_url: captureFixture(), path: 'C:/shots/enter.png', name: 'enter.png' });
      await sleep(400);
      await baTool('pen'); await baDrag(20, 20, 90, 70);
      window.__SMOKE_ARGS__.length = 0;
      baKey('Enter'); await sleep(400);
      if (document.getElementById('snip-edit').classList.contains('hidden')) errs.push('980: Enter closed the editor');
      if (visible(document.getElementById('confirm-modal'))) errs.push('980: Enter asked a question');
      if (callsFor('copy_image_data').length || callsFor('save_screenshot_now').length) errs.push('980: Enter copied or saved');
    }
""")
    failed += ar_probe('bz980b', 'screenshot editor: each bar action works on the edited image and keeps the editor open, except Keep as tile', 'index', '1000x780', BA_SEED, BA_COMMON + r"""
    if (!(await baOpen('C:/shots/first.png'))) { errs.push('980: the editor did not open'); }
    else {
      const el = (id) => document.getElementById(id);
      const open = () => !el('snip-edit').classList.contains('hidden');
      RESULTS.save_screenshot_now = () => 'C:/shots/saved.png';
      RESULTS.delete_screenshot_file = () => true;
      RESULTS.save_screenshot_as = () => 'D:/x/out.jpg';
      await baTool('pen'); await baDrag(20, 20, 90, 70);
      // Save as opens the format menu; the entry picked is the format sent
      window.__SMOKE_ARGS__.length = 0;
      el('snip-edit-saveas').click(); await sleep(200);
      const fmtMenu = document.querySelector('.snip-save-pop');
      const fmts = fmtMenu ? [...fmtMenu.querySelectorAll('button')].map((b) => b.dataset.format) : [];
      if (!fmtMenu || fmtMenu.classList.contains('hidden') || fmts.join() !== 'png,jpeg,webp,bmp') errs.push('980: the Save as menu shows ' + fmts.join());
      else if (callsFor('save_screenshot_as').length) errs.push('980: Save as saved before a format was picked');
      if (fmtMenu && !fmtMenu.querySelector('button.current')) errs.push('980: the menu marks no default format');
      fmtMenu.querySelector('[data-format=jpeg]').click(); await sleep(400);
      if (!fmtMenu.classList.contains('hidden')) errs.push('980: the Save as menu stayed open after a pick');
      const sa = callsFor('save_screenshot_as');
      if (sa.length !== 1 || sa[0].format !== 'jpeg' || !/^data:image\//.test(sa[0].dataUrl)) errs.push('980: Save as sent ' + JSON.stringify(sa.map((a) => a.format)));
      if (!open()) errs.push('980: Save as closed the editor');
      // New screenshot
      window.__SMOKE_ARGS__.length = 0;
      el('snip-edit-retry').click(); await sleep(200);
      if (callsFor('open_snip').length !== 1) errs.push('980: New screenshot did not start a capture');
      // Save as button: closes the editor and opens the image dialog with the edited image
      window.__SMOKE_ARGS__.length = 0;
      el('snip-edit-keep').click(); await sleep(500);
      if (open()) errs.push('980: Save as button left the editor open');
      if (el('modal').classList.contains('hidden')) errs.push('980: Save as button opened no dialog');
    }
""")
    failed += ar_probe('bz980c', 'screenshot editor: an opened image file has no New screenshot and Close copies its edits', 'index', '1000x780', BA_SEED, BA_COMMON + r"""
    await bootReady();
    window.__OPEN_EDIT_RESULT__ = { kind: 'image', data_url: captureFixture(), origin_dir: 'C:/Pictures', name: 'pic' };
    document.getElementById('snip-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    await sleep(150);
    const openBtn = document.getElementById('open-editor-pop-item');
    if (!openBtn) { errs.push('980: fixture: the open-in-editor menu did not show'); }
    else {
      openBtn.click(); await sleep(500);
      if (document.getElementById('snip-edit').classList.contains('hidden')) { errs.push('980: the file did not open in the editor'); }
      else {
        const retry = document.getElementById('snip-edit-retry');
        if (getComputedStyle(retry).display !== 'none') errs.push('980: an opened file shows New screenshot');
        await baTool('pen'); await baDrag(20, 20, 90, 70);
        window.__SMOKE_ARGS__.length = 0;
        document.getElementById('snip-edit-apply').click(); await baAsk('confirm-alt'); await sleep(400);
        if (callsFor('copy_image_data').length !== 1) errs.push('980: Close did not copy the edited file image');
        if (callsFor('save_screenshot_now').length) errs.push('980: Close saved an opened file into the screenshot folder');
      }
    }
""")
    failed += ar_probe('ocrcrop1', 'text recognition of an image file: the crop view opens first, reads only the chosen area (the whole image when untouched), cancels without a question, and leaves no trace on the next editor', 'index', '1000x780', BA_SEED, BA_COMMON + r"""
    await bootReady();
    const el = (id) => document.getElementById(id);
    const editorOpen = () => !el('snip-edit').classList.contains('hidden');
    const shown = (id) => el(id).offsetParent !== null;
    const ocrPick = async () => {
      window.__SMOKE_ARGS__.length = 0;
      window.__OPEN_EDIT_RESULT__ = { kind: 'image', data_url: captureFixture(), origin_dir: 'C:/Pictures', name: 'pic' };
      el('ocr-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      await sleep(200);
      el('ocr-menu-file').click();
      await sleep(600);
    };
    RESULTS.ocr_image = () => ({ text: 'whole file text', lang: 'en-US' });
    // 1. the crop view opens, nothing is read yet, and only what a crop view needs is on screen
    await ocrPick();
    if (!editorOpen()) errs.push('ocrcrop1: the picked image did not open in the editor');
    else {
      if (callsFor('ocr_image').length || callsFor('ocr_image_data').length) errs.push('ocrcrop1: the file was read before an area was chosen');
      const tools = [...document.querySelectorAll('#snip-edit-tools button[data-tool]')].filter((b) => b.offsetParent !== null).map((b) => b.dataset.tool);
      if (tools.join() !== 'crop,hand') errs.push('ocrcrop1: tools in the crop view are ' + tools.join());
      for (const id of ['snip-edit-saveas', 'snip-edit-keep', 'snip-edit-retry', 'snip-edit-scale', 'snip-edit-original']) {
        if (shown(id)) errs.push('ocrcrop1: ' + id + ' is shown in the crop view');
      }
      if (el('snip-edit-title').textContent !== 'Choose the area to read') errs.push('ocrcrop1: title is ' + el('snip-edit-title').textContent);
      if (!/Drag the frame/.test(el('snip-edit-nudge-hint').textContent) || !visible(el('snip-edit-nudge-hint').firstElementChild)) errs.push('ocrcrop1: the crop hint is missing');
      if (el('snip-edit-apply').textContent.trim() !== 'Recognize text') errs.push('ocrcrop1: apply reads ' + el('snip-edit-apply').textContent.trim());
      // 2. a smaller frame: only that area goes to the reader, nothing reaches the clipboard
      await baCropTo(20, 10, 120, 70);
      window.__SMOKE_ARGS__.length = 0;
      await sleep(700);
      if (callsFor('copy_image_data').length) errs.push('ocrcrop1: the crop view copied to the clipboard while framing');
      el('snip-edit-apply').click();
      await sleep(600);
      const od = callsFor('ocr_image_data');
      if (od.length !== 1 || !/^data:image\/png/.test(od[0].dataUrl || '')) errs.push('ocrcrop1: Recognize text made ' + od.length + ' ocr_image_data calls');
      else {
        const im = await pixelsOf(od[0].dataUrl);
        if (im.w !== 100 || im.h !== 60) errs.push('ocrcrop1: the read area is ' + im.w + 'x' + im.h + ', expected 100x60');
      }
      if (callsFor('ocr_image').length) errs.push('ocrcrop1: the whole file was read as well');
      if (callsFor('copy_image_data').length) errs.push('ocrcrop1: Recognize text copied the image');
      if (editorOpen()) errs.push('ocrcrop1: the crop view stayed open after Recognize text');
      if (!visible(el('ocr-modal'))) errs.push('ocrcrop1: the result dialog did not show');
      else if (el('ocr-result-text').value !== 'stub recognized text') errs.push('ocrcrop1: result text is ' + el('ocr-result-text').value);
      el('ocr-modal-close').click(); await sleep(200);
    }
    // 3. an untouched frame reads the whole image
    await ocrPick();
    el('snip-edit-apply').click(); await sleep(600);
    const whole = callsFor('ocr_image_data');
    if (whole.length !== 1) errs.push('ocrcrop1: an untouched frame made ' + whole.length + ' reads');
    else {
      const im = await pixelsOf(whole[0].dataUrl);
      if (im.w !== BAW || im.h !== BAH) errs.push('ocrcrop1: the untouched frame read ' + im.w + 'x' + im.h);
    }
    el('ocr-modal-close').click(); await sleep(200);
    // 4. Escape and the X cancel without a question and without reading
    await ocrPick();
    baKey('Escape'); await sleep(300);
    if (editorOpen() && el('confirm-modal') && visible(el('confirm-modal'))) errs.push('ocrcrop1: Escape asked a question');
    if (editorOpen()) { baKey('Escape'); await sleep(300); }
    if (editorOpen()) errs.push('ocrcrop1: Escape left the crop view open');
    if (visible(el('confirm-modal'))) errs.push('ocrcrop1: closing the crop view asked to save');
    if (callsFor('ocr_image_data').length || callsFor('ocr_image').length || callsFor('copy_image_data').length) errs.push('ocrcrop1: a cancelled crop view still read or copied');
    // 5. a normal capture right after shows the full editor again
    window.__FIRE__('snip-captured', { data_url: captureFixture(), path: 'C:/shots/first.png', name: 'ba.png' });
    await sleep(500);
    if (!editorOpen()) errs.push('ocrcrop1: a capture after the crop view did not open');
    else {
      for (const id of ['snip-edit-saveas', 'snip-edit-keep', 'snip-edit-scale', 'snip-edit-original']) {
        if (!shown(id)) errs.push('ocrcrop1: ' + id + ' stayed hidden after the crop view');
      }
      if (el('snip-edit-title').textContent === 'Choose the area to read') errs.push('ocrcrop1: the crop title stayed');
      if (el('snip-edit-apply').textContent.trim() === 'Recognize text') errs.push('ocrcrop1: the apply label stayed');
      if (document.querySelectorAll('#snip-edit-tools button[data-tool]').length < 5) errs.push('ocrcrop1: the full tool list did not return');
    }
""")
    failed += ar_probe('ocrcrop2', 'text recognition of an image file: with the crop step off the file is read directly', 'index', '1000x780',
                       '<script>window.__SEED_SETTINGS__ = { ui_flags: { ocrCropFirst: false } };</script>\n', BA_COMMON + r"""
    await bootReady();
    RESULTS.ocr_image = () => ({ text: 'whole file text', lang: 'en-US' });
    window.__SMOKE_ARGS__.length = 0;
    window.__OPEN_EDIT_RESULT__ = { kind: 'image', data_url: captureFixture(), origin_dir: 'C:/Pictures', name: 'pic' };
    document.getElementById('ocr-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    await sleep(200);
    document.getElementById('ocr-menu-file').click();
    await sleep(600);
    if (callsFor('ocr_image').length !== 1) errs.push('ocrcrop2: with the step off the file was not read directly');
    if (callsFor('open_file_in_editor').length) errs.push('ocrcrop2: with the step off the file opened in the editor');
    if (!document.getElementById('snip-edit').classList.contains('hidden')) errs.push('ocrcrop2: with the step off the editor opened');
    if (document.getElementById('ocr-result-text').value !== 'whole file text') errs.push('ocrcrop2: result text is ' + document.getElementById('ocr-result-text').value);
""")
    failed += ar_probe('ocrmenu3', 'text recognition from the clipboard with the crop step on: the picture opens in the crop view and only the chosen area is read', 'index', '1000x780', BA_SEED, BA_COMMON + r"""
    await bootReady();
    const el = (id) => document.getElementById(id);
    const editorOpen = () => !el('snip-edit').classList.contains('hidden');
    RESULTS.clipboard_has_image = () => true;
    RESULTS.ocr_clipboard_image = () => captureFixture();
    window.__SMOKE_ARGS__.length = 0;
    el('ocr-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    await sleep(300);
    el('ocr-menu-clip').click();
    await sleep(700);
    if (!editorOpen()) errs.push('ocrmenu3: the clipboard picture did not open the crop view');
    else {
      if (callsFor('ocr_image_data').length || callsFor('ocr_image').length) errs.push('ocrmenu3: the picture was read before an area was chosen');
      if (el('snip-edit-title').textContent !== 'Choose the area to read') errs.push('ocrmenu3: title is ' + el('snip-edit-title').textContent);
      await baCropTo(20, 10, 120, 70);
      await sleep(700);
      el('snip-edit-apply').click();
      await sleep(600);
      const od = callsFor('ocr_image_data');
      if (od.length !== 1) errs.push('ocrmenu3: Recognize text made ' + od.length + ' ocr_image_data calls');
      else {
        const im = await pixelsOf(od[0].dataUrl);
        if (im.w !== 100 || im.h !== 60) errs.push('ocrmenu3: the read area is ' + im.w + 'x' + im.h + ', expected 100x60');
      }
      if (editorOpen()) errs.push('ocrmenu3: the crop view stayed open');
      if (!visible(el('ocr-modal'))) errs.push('ocrmenu3: the result dialog did not show');
    }
""")
    failed += ar_probe('livecopy1', 'screenshot editor: edits reach the clipboard after a quiet half second, one copy per burst, none for an untouched capture, and Close cancels a pending one', 'index', '1000x780', BA_SEED, BA_COMMON + r'''
    if (!(await baOpen('C:/shots/first.png'))) { errs.push('livecopy1: the editor did not open'); }
    else {
      const copies = () => callsFor('copy_image_data');
      window.__SMOKE_ARGS__.length = 0;
      await sleep(800);
      if (copies().length) errs.push('livecopy1: an untouched capture was copied again');
      // one edit: nothing before the quiet period, one copy after it
      await baTool('pen'); await baDrag(20, 20, 90, 70);
      await sleep(250);
      if (copies().length) errs.push('livecopy1: the copy ran before the quiet period was over');
      await sleep(600);
      if (copies().length !== 1) errs.push('livecopy1: one edit made ' + copies().length + ' copies, expected 1');
      else {
        if (copies()[0].transient !== true) errs.push('livecopy1: the live copy is not marked transient (it would fill the clipboard history)');
        const im = await pixelsOf(copies()[0].dataUrl);
        if (![0, 1, 2, 3, 4, 5].some((k) => !near(im.px(20 + k * 12, 20 + k * 8), BGC, 6))) errs.push('livecopy1: the live copy lacks the stroke');
      }
      if (document.getElementById('toast').classList.contains('show')) errs.push('livecopy1: the live copy showed a notice');
      // two edits inside the quiet period: still one copy
      window.__SMOKE_ARGS__.length = 0;
      await baDrag(20, 90, 90, 110);
      await sleep(200);
      await baDrag(100, 20, 160, 70);
      await sleep(800);
      if (copies().length !== 1) errs.push('livecopy1: two quick edits made ' + copies().length + ' copies, expected 1');
      // undo copies too: the clipboard follows what the editor shows
      window.__SMOKE_ARGS__.length = 0;
      await baUndo();
      await sleep(800);
      if (copies().length !== 1) errs.push('livecopy1: undo made ' + copies().length + ' copies, expected 1');
      await baRedo();
      await sleep(800);
      if (copies().length !== 2) errs.push('livecopy1: redo did not copy once more, total ' + copies().length);
      // Leaving the window with a copy pending makes it at once, long before the quiet period ends
      window.__SMOKE_ARGS__.length = 0;
      await baDrag(120, 90, 150, 110);
      await sleep(100);
      window.dispatchEvent(new Event('blur'));
      await sleep(150);
      if (copies().length !== 1 || copies()[0].transient !== true) errs.push('livecopy1: a blur 100 ms after an edit made ' + copies().length + ' copies, expected 1 transient one before the quiet period');
      await sleep(700);
      if (copies().length !== 1) errs.push('livecopy1: the blurred copy was followed by another, total ' + copies().length);
      // Close with a copy pending: only the final copy of Close runs
      window.__SMOKE_ARGS__.length = 0;
      await baDrag(20, 20, 40, 40);
      document.getElementById('snip-edit-apply').click();
      await baAsk('confirm-alt');
      await sleep(900);
      if (copies().length !== 1) errs.push('livecopy1: Close with a pending copy made ' + copies().length + ' copies, expected the final 1');
      else if (copies()[0].transient) errs.push('livecopy1: the final copy on Close is kept out of the clipboard history');
    }
''')
    failed += ar_probe('livecopy2', 'screenshot editor: a failed clipboard copy says so, and the copy on Close waits for a live copy still running', 'index', '1000x780', BA_SEED, BA_COMMON + r'''
    if (!(await baOpen('C:/shots/first.png'))) { errs.push('livecopy2: the editor did not open'); }
    else {
      const copies = () => callsFor('copy_image_data');
      const toastText = () => document.getElementById('toast').textContent;
      RESULTS.copy_image_data = () => { throw 'clipboard write failed'; };
      document.getElementById('toast').textContent = '';
      await baTool('pen'); await baDrag(20, 20, 90, 70);
      await sleep(900);
      if (!/clipboard could not be written/i.test(toastText())) errs.push('livecopy2: a failed live copy showed no notice, toast is ' + JSON.stringify(toastText()));
      RESULTS.copy_image_data = () => null;
      // A live copy whose answer is slow: Close must not start its copy before that answer,
      // or the older live image could land on the clipboard last.
      window.__STUB_DELAY_MS__ = { copy_image_data: 700 };
      window.__SMOKE_ARGS__.length = 0;
      await baDrag(20, 90, 90, 110);
      await sleep(650);
      if (copies().length !== 1) errs.push('livecopy2: fixture: expected the live copy to be running, calls ' + copies().length);
      document.getElementById('snip-edit-apply').click();
      await baAsk('confirm-alt');
      await sleep(200);
      if (copies().length !== 1) errs.push('livecopy2: the copy on Close started while the live copy was still running');
      await sleep(1200);
      window.__STUB_DELAY_MS__ = {};
      const c = copies();
      if (c.length !== 2 || c[1].transient) errs.push('livecopy2: expected the live copy then the final copy, got ' + JSON.stringify(c.map((x) => x.transient)));
    }
''')
    failed += ar_probe('closeask1', 'screenshot editor: closing with edits that are in no file asks Save / Don\'t save / Cancel', 'index', '1000x780', '', BA_COMMON + r"""
    const cm = document.getElementById('confirm-modal'), edit = document.getElementById('snip-edit');
    const isOpen = () => !edit.classList.contains('hidden');
    const draw = async () => { await baTool('pen'); await baDrag(20, 20, 90, 70); };
    const esc2 = async () => { baKey('Escape'); await sleep(100); baKey('Escape'); await sleep(250); }; // the first one only deselects the just-drawn shape
    if (!(await baOpen(''))) { errs.push('closeask1: the editor did not open'); }
    else {
      await draw();
      await esc2();
      if (!visible(cm)) errs.push('closeask1: Escape on an edited shot did not ask');
      else {
        const lab = (id) => document.getElementById(id).textContent.trim();
        if (lab('confirm-ok') !== 'Save' || lab('confirm-alt') !== "Don't save" || lab('confirm-cancel') !== 'Cancel') errs.push('closeask1: buttons read ' + [lab('confirm-ok'), lab('confirm-alt'), lab('confirm-cancel')].join(' / '));
        document.getElementById('confirm-cancel').click(); await sleep(250);
        if (!isOpen()) errs.push('closeask1: Cancel closed the editor');
      }
      // Dont save: closed, the clipboard gets the edit once (not transient), no file is written.
      window.__SMOKE_ARGS__.length = 0;
      await esc2();
      await baAsk('confirm-alt'); await sleep(300);
      if (isOpen()) errs.push('closeask1: Dont save left the editor open');
      const cp = callsFor('copy_image_data');
      if (cp.length !== 1 || cp[0].transient !== false) errs.push('closeask1: Dont save made ' + cp.length + ' copies, first transient ' + JSON.stringify(cp[0] && cp[0].transient));
      if (callsFor('save_screenshot_as').length) errs.push('closeask1: Dont save wrote a file');
      // Save without the folder save: the Save as dialog; a refused path keeps the editor, a path closes it.
      if (!(await baOpen(''))) { errs.push('closeask1: the editor did not reopen'); }
      else {
        await draw();
        RESULTS.save_screenshot_as = () => null;
        document.getElementById('snip-edit-close').click();
        await baAsk('confirm-ok'); await sleep(300);
        if (!isOpen()) errs.push('closeask1: a Save as that gave no path closed the editor');
        RESULTS.save_screenshot_as = () => 'C:/x.png';
        document.getElementById('snip-edit-close').click();
        await baAsk('confirm-ok'); await sleep(300);
        if (isOpen()) errs.push('closeask1: Save with a path left the editor open');
      }
      // Saved through Save as: Close asks nothing.
      if (!(await baOpen(''))) { errs.push('closeask1: the editor did not reopen (2)'); }
      else {
        await draw();
        RESULTS.save_screenshot_as = () => 'C:/y.png';
        document.getElementById('snip-edit-saveas').click(); await new Promise((r) => setTimeout(r, 60)); document.querySelector('.snip-save-pop button.current').click(); await sleep(300);
        document.getElementById('snip-edit-close').click(); await sleep(300);
        if (visible(cm)) errs.push('closeask1: Close after Save as asked again');
        if (isOpen()) errs.push('closeask1: Close after Save as left the editor open');
      }
    }
""")
    failed += ar_probe('closeask2', 'screenshot editor: a new capture over an edited shot asks the same question', 'index', '1000x780', '', BA_COMMON + r"""
    const cm = document.getElementById('confirm-modal'), live = document.getElementById('snip-edit-live');
    const shot = (w) => { const cv = document.createElement('canvas'); cv.width = w; cv.height = 90; const g = cv.getContext('2d'); g.fillStyle = '#88aacc'; g.fillRect(0, 0, w, 90); return cv.toDataURL('image/png'); };
    const second = async (name) => { window.__FIRE__('snip-captured', { data_url: shot(160), path: 'C:/shots/' + name + '.png', name: name + '.png' }); await sleep(300); };
    if (!(await baOpen('C:/shots/old.png'))) { errs.push('closeask2: the editor did not open'); }
    else {
      await baTool('pen'); await baDrag(20, 20, 90, 70);
      window.__SMOKE_ARGS__.length = 0;
      await second('new');
      if (!visible(cm)) errs.push('closeask2: a new shot over an edited one did not ask');
      else document.getElementById('confirm-alt').click();
      await sleep(400);
      if (live.width !== 160) errs.push('closeask2: Dont save did not open the new shot, width ' + live.width);
      if (callsFor('copy_image_data').length) errs.push('closeask2: the replaced shot reached the clipboard');
    }
""")
    failed += ar_probe('closeask2b', 'screenshot editor: a new capture over an edited, auto-saved shot asks Save / Don\'t save / Cancel', 'index', '1000x780', BA_SEED, BA_COMMON + r"""
    const cm = document.getElementById('confirm-modal'), live = document.getElementById('snip-edit-live');
    const shot = (w) => { const cv = document.createElement('canvas'); cv.width = w; cv.height = 90; const g = cv.getContext('2d'); g.fillStyle = '#88aacc'; g.fillRect(0, 0, w, 90); return cv.toDataURL('image/png'); };
    const second = async (name) => { window.__FIRE__('snip-captured', { data_url: shot(160), path: 'C:/shots/' + name + '.png', name: name + '.png' }); await sleep(300); };
    RESULTS.save_screenshot_now = () => 'C:/shots/saved.png';
    RESULTS.delete_screenshot_file = () => true;
    if (!(await baOpen('C:/shots/old.png'))) { errs.push('closeask2b: the editor did not open'); }
    else {
      await baTool('pen'); await baDrag(20, 20, 90, 70);
      window.__SMOKE_ARGS__.length = 0;
      await second('n1');
      if (!visible(cm)) errs.push('closeask2b: a new shot over an edited one did not ask');
      else document.getElementById('confirm-cancel').click();
      await sleep(300);
      if (live.width !== 200) errs.push('closeask2b: Cancel did not keep the old editor, width ' + live.width);
      if (callsFor('save_screenshot_now').length) errs.push('closeask2b: Cancel saved the old shot');
      window.__SMOKE_ARGS__.length = 0;
      await second('n2');
      if (visible(cm)) document.getElementById('confirm-ok').click();
      await until(() => live.width === 160, 40);
      const saves = callsFor('save_screenshot_now');
      if (saves.length !== 1 || saves[0].replace !== 'C:/shots/old.png') errs.push('closeask2b: Save wrote ' + saves.length + ' files for the old shot: ' + JSON.stringify(saves.map((x) => x.replace)));
      if (live.width !== 160) errs.push('closeask2b: Save did not open the new shot, width ' + live.width);
      await baTool('pen'); await baDrag(20, 20, 90, 70);
      window.__SMOKE_ARGS__.length = 0;
      window.__FIRE__('snip-captured', { data_url: captureFixture(), path: 'C:/shots/n3.png', name: 'n3.png' });
      await sleep(300);
      if (visible(cm)) document.getElementById('confirm-alt').click();
      await until(() => live.width === 200, 40);
      if (callsFor('save_screenshot_now').length) errs.push('closeask2b: Dont save still saved the old shot');
      if (live.width !== 200) errs.push('closeask2b: Dont save did not open the new shot, width ' + live.width);
    }
""")
    failed += ar_probe('closeask3', 'screenshot editor: with the folder save on the question still comes and Save writes the folder file once', 'index', '1000x780', BA_SEED, BA_COMMON + r"""
    const cm = document.getElementById('confirm-modal'), edit = document.getElementById('snip-edit');
    const isOpen = () => !edit.classList.contains('hidden');
    const draw = async () => { await baTool('pen'); await baDrag(20, 20, 90, 70); };
    const esc2 = async () => { baKey('Escape'); await sleep(100); baKey('Escape'); await sleep(250); };
    RESULTS.save_screenshot_now = () => 'C:/shots/saved.png';
    RESULTS.delete_screenshot_file = () => true;
    if (!(await baOpen('C:/shots/first.png'))) { errs.push('closeask3: the editor did not open'); }
    else {
      await draw();
      window.__SMOKE_ARGS__.length = 0;
      await esc2();
      if (!visible(cm)) errs.push('closeask3: Escape on an edited shot did not ask with the folder save on');
      document.getElementById('confirm-alt').click(); await sleep(400);
      if (isOpen()) errs.push('closeask3: Dont save left the editor open');
      if (callsFor('save_screenshot_now').length) errs.push('closeask3: Dont save wrote the folder file');
      const cp = callsFor('copy_image_data');
      if (cp.length !== 1 || cp[0].transient !== false) errs.push('closeask3: Dont save made ' + cp.length + ' copies');
      if (!(await baOpen('C:/shots/second.png'))) { errs.push('closeask3: reopen failed'); }
      else {
        await draw();
        window.__SMOKE_ARGS__.length = 0;
        document.getElementById('snip-edit-close').click();
        await baAsk('confirm-ok'); await sleep(400);
        if (isOpen()) errs.push('closeask3: Save left the editor open');
        if (callsFor('save_screenshot_now').length !== 1) errs.push('closeask3: Save wrote ' + callsFor('save_screenshot_now').length + ' folder files, expected 1');
        if (callsFor('save_screenshot_as').length) errs.push('closeask3: Save opened Save as with the folder save on');
      }
      if (!(await baOpen('C:/shots/third.png'))) { errs.push('closeask3: reopen 2 failed'); }
      else {
        await draw();
        RESULTS.save_screenshot_now = () => '';
        document.getElementById('snip-edit-close').click();
        await baAsk('confirm-ok'); await sleep(400);
        if (!isOpen()) errs.push('closeask3: a failed folder save closed the editor');
        RESULTS.save_screenshot_now = () => 'C:/shots/saved.png';
        document.getElementById('snip-edit-close').click();
        await baAsk('confirm-alt'); await sleep(300);
      }
      if (!(await baOpen('C:/shots/fourth.png'))) { errs.push('closeask3: reopen 3 failed'); }
      else {
        document.getElementById('snip-edit-close').click(); await sleep(300);
        if (visible(cm)) errs.push('closeask3: closing an untouched shot asked');
        if (isOpen()) errs.push('closeask3: closing an untouched shot left the editor open');
      }
    }
""")
    failed += ar_probe('front1', 'screenshot editor: a new capture lies in front of an open dialog, the picture viewer and the tour and gets the keys', 'index', '1000x780', '', BA_COMMON + r"""
    await bootReady();
    const el = (id) => document.getElementById(id);
    const editor = el('snip-edit');
    const onTop = () => { const n = document.elementFromPoint(innerWidth / 2, innerHeight / 2); return !!n && editor.contains(n); };
    el('modal').classList.remove('hidden');
    (await import('./windowChrome.js')).openLightbox(captureFixture(), false);
    el('tour-modal').classList.remove('hidden');
    if (!(await baOpen(''))) { errs.push('front1: the editor did not open'); }
    else {
      if (!onTop()) errs.push('front1: something lies over the new screenshot: ' + document.elementFromPoint(innerWidth / 2, innerHeight / 2)?.closest('[id]')?.id);
      if (visible(el('lightbox'))) errs.push('front1: the picture viewer stayed open');
      if (el('tour-modal').getClientRects().length) errs.push('front1: the tour lies over the editor');
      baKey('Escape'); await sleep(300);
      if (visible(editor)) errs.push('front1: Escape did not reach the editor');
      if (!visible(el('modal'))) errs.push('front1: the dialog behind the editor was closed');
      if (!el('tour-modal').getClientRects().length) errs.push('front1: the tour did not come back');
      el('tour-modal').classList.add('hidden');
      // a dialog that is raised from the editor still lies over it
      el('modal').classList.add('hidden');
      await baOpen('');
      el('modal').classList.remove('hidden', 'under-editor');
      if (onTop()) errs.push('front1: a dialog opened over the editor lies behind it');
    }
""")
    failed += ar_probe('front2', 'screenshot editor: the crop view for text recognition takes the close tooltip off its main button', 'index', '1000x780', '<script>window.__SEED_SETTINGS__ = { ui_flags: { ocrCropFirst: true } };</script>\n', BA_COMMON + r"""
    const apply = document.getElementById('snip-edit-apply');
    const hover = () => apply.dispatchEvent(new PointerEvent('pointerover', { bubbles: true }));
    if (!(await baOpen(''))) { errs.push('front2: the editor did not open'); }
    else {
      hover();
      if (!apply.dataset.tip) errs.push('front2: the main button has no tooltip to begin with');
      document.getElementById('snip-edit-close').click(); await sleep(300);
      RESULTS.clipboard_has_image = () => true;
      RESULTS.ocr_clipboard_image = () => captureFixture();
      document.getElementById('ocr-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      const item = () => document.getElementById('ocr-menu-clip');
      await until(() => item() && visible(item()), 40);
      item().click();
      await until(() => visible(document.getElementById('snip-edit')), 40); await sleep(200);
      hover(); await sleep(700);
      if (apply.dataset.tip || apply.title) errs.push('front2: the recognise button still says ' + JSON.stringify(apply.dataset.tip || apply.title));
    }
""")
    return failed
