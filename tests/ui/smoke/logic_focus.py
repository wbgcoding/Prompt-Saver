"""Focus probes of the main window (run through smoke_test.py --only logic_focus, one boot each): the tag
manager hands focus back to its button."""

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

PROBES = (
    ("tagmgr-focus", TAG_FOCUS_PROBE),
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
