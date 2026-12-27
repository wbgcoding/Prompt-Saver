"""Focus and save-order probes of the main window (run from logic.py, one boot each): the tag
manager hands focus back to its button, a rebuild of the expert menu keeps keyboard focus on its
twin control, and a drag across the palette picker saves in order."""

# The tag manager is a dialog like about and trash: it remembers its opener and gives focus back.
TAG_FOCUS_PROBE = """
    // tagmgr-focus:
    {
      const core = await import('./core.js');
      const tg = await import('./tags.js');
      core.prompts[0].tags = ['Probe'];
      $('library-btn').click();
      await until(() => visible($('library')), 40);
      tg.renderTagFilter();
      const manage = [...$('library-tagbar').querySelectorAll('.tag-action')].pop();
      if (!manage) throw new Error('tagmgr-focus: no manage button');
      manage.focus();
      manage.click();
      await sleep(100);
      if (!visible($('tag-modal'))) errs.push('tagmgr-focus: the manager did not open');
      else if (!$('tag-modal').contains(document.activeElement)) errs.push('tagmgr-focus: focus did not move into the manager, it is on ' + document.activeElement.tagName);
      // The user tabs on inside the dialog; the closing must not strand focus on the hidden part.
      $('tag-modal').querySelector('button:not(#tag-modal-close)')?.focus();
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
      await sleep(100);
      if (visible($('tag-modal'))) errs.push('tagmgr-focus: Escape did not close the manager');
      if (document.activeElement !== manage) errs.push('tagmgr-focus: focus after Escape is on ' + (document.activeElement.id || document.activeElement.className || document.activeElement.tagName) + ', not on the manage button');
      // The close button hands focus back as well.
      manage.focus();
      manage.click();
      await sleep(100);
      $('tag-modal-close').focus();
      $('tag-modal-close').click();
      await sleep(100);
      if (document.activeElement !== manage) errs.push('tagmgr-focus: focus after the close button is not on the manage button');
    }
"""

# A rebuild of the expert menu (tab switch, a gating switch) keeps keyboard focus on the same control.
EXPERT_FOCUS_PROBE = """
    // expert-focus:
    {
      const reg = await import('./expertMenuRegistry.js');
      $('gear').click();
      await sleep(200);
      $('expert-open').click();
      await sleep(300);
      const tabs = () => [...document.querySelectorAll('#expert-tabs-bar .expert-tab')];
      if (tabs().length < 3) throw new Error('expert-focus: the expert menu shows ' + tabs().length + ' tabs');
      const where = () => {
        const a = document.activeElement;
        return a ? (a.id || a.className || a.tagName) : 'none';
      };
      // A tab pressed with Enter rebuilds the bar: focus stays on the (new) active tab.
      tabs()[2].focus();
      tabs()[2].click();
      await sleep(150);
      const active = document.querySelector('#expert-tabs-bar .expert-tab.active');
      if (!active || active !== tabs()[2]) errs.push('expert-focus: the third tab is not the active one');
      if (document.activeElement !== active) errs.push('expert-focus: after a tab press focus is on ' + where());
      // A gating switch rebuilds the rows: focus stays on that row's switch.
      let found = null;
      for (let i = 0; i < tabs().length && !found; i++) {
        tabs()[i].click();
        await sleep(120);
        for (const row of document.querySelectorAll('#expert-flags label.switch-field[data-setting-row]')) {
          const key = row.dataset.settingRow;
          if (reg.GATING_FLAGS.has(key) && key !== 'promptSync' && !row.querySelector('input').disabled) { found = key; break; }
        }
      }
      if (!found) throw new Error('expert-focus: no gating switch on any tab');
      const sw = () => document.querySelector('#expert-flags [data-setting-row="' + found + '"] input.switch');
      const old = sw();
      old.focus();
      old.click();
      await sleep(300);
      if (document.activeElement !== sw()) errs.push('expert-focus: the switch ' + found + ' itself lost the focus, it is on ' + where());
      // The rows fold in place, a late answer still redraws the page.
      const menu = await import('./expertMenu.js');
      menu.renderExpert();
      await sleep(300);
      if (sw() === old) errs.push('expert-focus: the row was not rebuilt, the case proves nothing (' + found + ')');
      if (document.activeElement !== sw()) errs.push('expert-focus: after toggling ' + found + ' focus is on ' + where());
      // Focus the user put elsewhere (the search box) is not taken over by a rebuild.
      $('expert-search').focus();
      sw().click();
      menu.renderExpert();
      await sleep(300);
      if (document.activeElement !== $('expert-search')) errs.push('expert-focus: a rebuild took focus from the search box, it is on ' + where());
    }
"""

# A drag across the palette picker saves one colour change at a time and ends on the last colour.
PALETTE_PROBE = """
    // palette-drag:
    {
      const core = await import('./core.js');
      $('gear').click();
      await sleep(200);
      $('expert-open').click();
      await sleep(300);
      const tabs = () => [...document.querySelectorAll('#expert-tabs-bar .expert-tab')];
      let swatch = null;
      for (let i = 0; i < tabs().length && !swatch; i++) {
        tabs()[i].click();
        await sleep(120);
        swatch = document.querySelector('#expert-flags .palette-swatch');
      }
      if (!swatch) throw new Error('palette-drag: no palette row on any tab');
      const start = core.COLORS[1];
      window.__STUB_DELAY_MS__ = { set_ui_text: 12, remap_colors: 8, get_state: 30 };
      const before = argsOf('set_ui_text').length;
      swatch.click();
      await sleep(50);
      const pop = document.querySelector('.color-pop:not(.hidden)');
      if (!pop) throw new Error('palette-drag: the colour popover did not open');
      const hue = pop.querySelector('.cp-hue');
      const PICKS = 30;
      for (let i = 0; i < PICKS; i++) {
        hue.value = String(20 + i * 9);
        hue.dispatchEvent(new Event('input', { bubbles: true }));
        await sleep(3);
      }
      const want = pop.querySelector('.cp-hex').value.toLowerCase();
      await sleep(1500);
      window.__STUB_DELAY_MS__ = {};
      const saves = argsOf('set_ui_text').slice(before).map((c) => c[1]).filter((a) => a.key === 'palette');
      if (saves.length >= PICKS / 2) errs.push('palette-drag: ' + PICKS + ' picks made ' + saves.length + ' saves, not coalesced');
      const stored = JSON.parse(saves[saves.length - 1].value)[0].toLowerCase();
      if (stored !== want) errs.push('palette-drag: the last save holds ' + stored + ', the last pick was ' + want);
      const live = core.COLORS[1].toLowerCase();
      if (live !== want) errs.push('palette-drag: the live palette ends on ' + live + ', the last pick was ' + want);
      const shown = document.querySelector('#expert-flags .palette-swatch');
      if (shown && (shown.title || '').toLowerCase() !== want) errs.push('palette-drag: the swatch shows ' + shown.title + ', the last pick was ' + want);
      const state = await window.__TAURI__.core.invoke('get_state');
      const inStore = JSON.parse(state.settings.ui_texts.palette)[0].toLowerCase();
      if (inStore !== want) errs.push('palette-drag: the store holds ' + inStore + ', the last pick was ' + want);
      // The colour of the prompts follows the chain of remaps from the first colour to the last.
      let at = start.toLowerCase();
      for (const call of argsOf('remap_colors').map((c) => c[1])) for (const [from, to] of call.pairs) if (from.toLowerCase() === at) at = to.toLowerCase();
      if (at !== want) errs.push('palette-drag: the remap chain takes ' + start + ' to ' + at + ', not to ' + want);
    }
"""

PROBES = (
    ("tagmgr-focus", TAG_FOCUS_PROBE),
    ("expert-focus", EXPERT_FOCUS_PROBE),
    ("palette-drag", PALETTE_PROBE),
)


def run(browser, tmp):
    from .logic import _boot
    failed = 0
    for tag, body in PROBES:
        errs = _boot(browser, tmp, tag, body)
        print(f"-- ui focus and save order ({tag})")
        for e in errs:
            print(f"   FAIL: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")
    return failed
