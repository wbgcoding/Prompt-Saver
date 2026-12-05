"""A plain edit redraws only its own tile and does not refetch the state; the grid looks the same as after a full rebuild."""
from .arprobe import make_ar_probe


def run(browser, tmp):
    ar_probe = make_ar_probe(browser, tmp)
    return ar_probe('btp01', 'grid edit: saving one prompt rebuilds only its tile, skips get_state and matches a full rebuild', 'index', '1000x780', '', r"""
    await bootReady();
    const ed = await import('./editorSession.js');
    const grid = document.getElementById('grid');
    const tiles = () => [...grid.querySelectorAll('.tile')];
    await sleep(300);
    const total = tiles().length;
    if (total < 4) errs.push('btp01: the fixture shows only ' + total + ' tiles');
    tiles().forEach((el) => { el.__old = true; });
    const states = callsFor('get_state').length;
    const target = tiles()[2].dataset.id;
    await ed.editPrompt(target);
    await until(() => !document.getElementById('modal').classList.contains('hidden'), 40);
    document.getElementById('modal-name').value = 'Patched name';
    document.getElementById('modal-confirm').click();
    await until(() => tiles().some((el) => el.dataset.id === target && !el.__old), 40);
    await sleep(300);
    const fresh = tiles().filter((el) => !el.__old);
    if (fresh.length !== 1 || fresh[0].dataset.id !== target) errs.push('btp01: expected exactly the edited tile rebuilt, saw ' + fresh.map((el) => el.dataset.id).join(','));
    if (tiles().length !== total) errs.push('btp01: the tile count changed from ' + total + ' to ' + tiles().length);
    if (callsFor('get_state').length !== states) errs.push('btp01: the edit refetched the state ' + (callsFor('get_state').length - states) + ' time(s)');
    const nameOf = (id) => (tiles().find((el) => el.dataset.id === id) || {}).textContent;
    if (!/Patched name/.test(nameOf(target) || '')) errs.push('btp01: the new name is not on the tile');
    const core = await import('./core.js');
    const held = core.prompts.find((p) => p.id === target);
    if (!held || held.name !== 'Patched name') errs.push('btp01: the held prompt list still has the old name');
    const patched = grid.innerHTML;
    // A full rebuild from the stored state looks the same.
    window.__FIRE__('store-synced');
    await until(() => tiles().every((el) => !el.__old), 40);
    await sleep(400);
    if (grid.innerHTML !== patched) {
      let i = 0;
      while (i < patched.length && patched[i] === grid.innerHTML[i]) i++;
      errs.push('btp01: the patched grid differs from a full rebuild near: ' + patched.slice(Math.max(0, i - 60), i + 80) + ' <> ' + grid.innerHTML.slice(Math.max(0, i - 60), i + 80));
    }
    """)
