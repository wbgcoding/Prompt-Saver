"""The prompt-updated event carries no picture: a pill shows it after a follow-up fetch, and only when its revision changed."""
from .arprobe import make_ar_probe

# Drag-out switched on the way the main window does it, and one armed drag: the text it carried.
DRAG_PREP = r"""
    const dragOn = async () => {
      await window.__TAURI__.core.invoke('set_ui_flag', { key: 'dragOut', enabled: true });
      window.__FIRE__('settings-changed');
      await sleep(400);
    };
    const dragText = (press, target, release) => {
      press.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0, altKey: true, screenX: 400, screenY: 400 }));
      const ev = new DragEvent('dragstart', { bubbles: true, cancelable: true, dataTransfer: new DataTransfer() });
      target.dispatchEvent(ev);
      const text = ev.dataTransfer.getData('text/plain');
      release.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0, screenX: 400, screenY: 400 }));
      return text;
    };
"""

PIXEL = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="


def run(browser, tmp):
    ar_probe = make_ar_probe(browser, tmp)
    failed = ar_probe('bpu02', 'pill update: a prompt turned confidential takes its text out of the drag', 'floating', '240x60', '', DRAG_PREP + r"""
    await until(() => callsFor('resize_float_pill').length > 0, 100);
    await dragOn();
    const pill = document.getElementById('pill');
    window.__FIRE__('prompt-updated', { id: 'p0', name: 'Open', text: 'plain words', color: '', variants: [], has_image: false, image_rev: 0 });
    await until(() => pill.title === 'Open', 40);
    const before = dragText(pill, pill, window);
    if (before !== 'plain words') errs.push('bpu02: the pill drag should carry the plain text first, got ' + JSON.stringify(before));
    // Turning a prompt confidential needs the open vault, so the pill may read it back.
    window.__STUB_RESULTS__.secret_vault_status = () => ({ unlocked: true, configured: true, remaining_secs: null });
    window.__STUB_RESULTS__.get_prompt = () => ({ id: 'p0', name: 'Closed', text: 'plain words', secret: true, color: '', variants: [], image: '' });
    window.__FIRE__('prompt-updated', { id: 'p0', name: 'Closed', text: 'enc:sealed', secret: true, color: '', variants: [], has_image: false, image_rev: 0 });
    await until(() => pill.title === 'Closed', 40);
    if (pill.title !== 'Closed') errs.push('bpu02: the confidential state never reached the pill');
    const after = dragText(pill, pill, window);
    if (after !== '') errs.push('bpu02: a confidential pill still drags text ' + JSON.stringify(after));
    """)
    failed += ar_probe('bpu03', 'folder update: a member turned confidential takes its text out of the drag', 'folder', '520x420', '', DRAG_PREP + r"""
    const member = (extra) => Object.assign({ id: 'p0', name: 'Open', text: 'plain words', color: '', variants: [], image: '' }, extra || {});
    let shown = member();
    window.__STUB_RESULTS__.float_folder_state = () => ({ id: 'f1', name: 'Drafts', scale: 1, cols: 3, members: [shown] });
    await until(() => document.getElementById('fname').textContent !== '', 100);
    await dragOn();
    window.__FIRE__('folder-changed');
    await sleep(200);
    const icon = document.getElementById('icon');
    icon.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
    window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0 }));
    const tile = () => document.querySelector('#grid .folder-member[data-id="p0"]');
    await until(() => !!tile(), 60);
    if (!tile()) errs.push('bpu03: the folder did not open');
    else {
      const before = dragText(tile(), tile(), window);
      if (before !== 'plain words') errs.push('bpu03: the member drag should carry the plain text first, got ' + JSON.stringify(before));
      shown = member({ name: 'Closed', text: 'enc:sealed', secret: true });
      window.__FIRE__('prompt-updated', shown);
      await until(() => tile() && tile().textContent.includes('Closed'), 60);
      if (!tile().textContent.includes('Closed')) errs.push('bpu03: the confidential state never reached the folder');
      const after = dragText(tile(), tile(), window);
      if (after !== '') errs.push('bpu03: a confidential member still drags text ' + JSON.stringify(after));
    }
    """)
    return failed + ar_probe('bpu01', 'pill update: a slim prompt-updated event shows the picture after one fetch per revision', 'floating', '240x60', '', r"""
    await until(() => callsFor('resize_float_pill').length > 0, 100);
    const img = document.getElementById('img');
    const pill = document.getElementById('pill');
    let served = '%s';
    window.__STUB_RESULTS__.prompt_image = () => served;
    const slim = (rev, extra) => Object.assign({ id: 'p0', name: 'Slim', text: 'x', color: '#336699', show_image: true,
      image: '', has_image: true, image_rev: rev, variants: [], caption: '' }, extra || {});
    const fetches = () => callsFor('prompt_image').length;
    const before = fetches();
    window.__FIRE__('prompt-updated', slim(7));
    await until(() => img.getAttribute('src') === served, 40);
    if (img.getAttribute('src') !== served) errs.push('bpu01: the picture did not show after the slim event, src ' + img.getAttribute('src'));
    if (!pill.classList.contains('has-image')) errs.push('bpu01: the pill is not in picture mode');
    if (fetches() !== before + 1) errs.push('bpu01: expected one prompt_image fetch, saw ' + (fetches() - before));
    // Same revision: the picture stays, nothing is fetched again.
    window.__FIRE__('prompt-updated', slim(7, { name: 'Renamed' }));
    await sleep(150);
    if (fetches() !== before + 1) errs.push('bpu01: an unchanged revision fetched the picture again');
    if (document.getElementById('label').textContent !== 'Renamed') errs.push('bpu01: the new name did not show');
    if (img.getAttribute('src') !== served) errs.push('bpu01: the picture vanished on an event with the same revision');
    // A new revision: fetched once more.
    served = served + '#2';
    window.__FIRE__('prompt-updated', slim(8));
    await until(() => img.getAttribute('src') === served, 40);
    if (img.getAttribute('src') !== served) errs.push('bpu01: a new revision did not bring the new picture');
    if (fetches() !== before + 2) errs.push('bpu01: expected two fetches in total, saw ' + (fetches() - before));
    // The picture was removed: back to the plain pill, no fetch.
    window.__FIRE__('prompt-updated', slim(0, { has_image: false }));
    await sleep(150);
    if (pill.classList.contains('has-image')) errs.push('bpu01: the pill still shows a picture after it was removed');
    if (fetches() !== before + 2) errs.push('bpu01: removing the picture fetched something');
    """ % PIXEL)
