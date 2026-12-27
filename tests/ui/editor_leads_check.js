// Editor, release notes and focus details: the picture of a changed PDF page is waited for by a
// save, a drop never opens the editor under a higher dialog, an inserted placeholder keeps
// Ctrl+Z, wrapped bullets of the release notes stay one bullet, and closed dialogs and menus
// give the focus back.
// UI_CHECK_DIR points the test at another copy of ui/ (to prove it fails on older code).
// Run:  node tests/ui/editor_leads_check.js      Exit: 0 = clean, 1 = problems.
const { read, extractBlock, problems, check, pending, later, section, run } = require("./main_window_fixes_lib.js");

// The body of the handler that starts right after `marker`.
function handlerAfter(src, marker) {
  const at = src.indexOf(marker);
  if (at < 0) throw new Error(`could not find: ${marker}`);
  const open = src.indexOf("{", src.indexOf("=>", at));
  let depth = 0;
  for (let i = open; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(open, i + 1);
  }
  throw new Error(`unbalanced braces after: ${marker}`);
}

section(() => {
  const body = handlerAfter(read("editorBind.js"), 'modal.pdfPage.addEventListener("change"');
  let deliver, tracked = null;
  const modalState = { filePath: "a.pdf", image: "old", pdfPage: 0 };
  const sb = run(`let previewReq = 0, replacing = null; const change = async () => ${body};`, {
    modalState, modalSession: 1, modal: { pdfPage: { value: "3" }, img: {} }, Math, Number,
    loadFilePreview: () => new Promise((r) => { deliver = r; }),
    trackFilePreview: (work) => { tracked = work; },
  });
  later(async () => {
    const done = run("change()", sb) && sb;
    check(!!done && tracked !== null, "the preview of a new PDF page is tracked, so a save waits for it");
    deliver("new");
    await tracked;
    check(modalState.image === "new" && modalState.pdfPage === 2, "the tracked work ends with the new picture in place");
  });
});

section(() => {
  const src = read("editorBind.js");
  const code = extractBlock(src, "function editorWouldBeCovered(");
  const own = { z: "55" };
  const covered = (...open) => {
    const sb = run(`${code}\nglobalThis.answer = editorWouldBeCovered();`, {
      $: () => own, Number, getComputedStyle: (el) => ({ zIndex: el.z }),
      document: { querySelectorAll: () => open },
    });
    return sb.answer;
  };
  check(covered() === false, "nothing open: a drop opens the editor");
  check(covered(own) === false, "the editor does not count as covering itself");
  check(covered({ z: "50" }) === false, "a dialog below the editor does not stop the drop");
  check(covered({ z: "80" }) === true, "a dialog above the editor stops the drop");
  check((src.match(/editorWouldBeCovered\(\)\) return/g) || []).length === 2, "file and text drops both ask");
});

section(() => {
  const code = extractBlock(read("editorFields.js"), "export function insertVarToken(").replace("export ", "");
  const go = (focusable) => {
    const commands = [], events = [];
    const document = {
      activeElement: null,
      execCommand: (name, _ui, text) => { commands.push([name, text]); return true; },
    };
    const ta = {
      value: "ab", selectionStart: 1, selectionEnd: 1,
      focus() { if (focusable) document.activeElement = ta; },
      setSelectionRange() {}, dispatchEvent: (e) => { events.push(e.type); },
    };
    run(`${code}\ninsertVarToken("name");`, { modal: { text: ta }, document, Event: class { constructor(type) { this.type = type; } } });
    return { commands, events, value: ta.value };
  };
  const shown = go(true);
  check(shown.commands.length === 1 && shown.commands[0][1] === "{?name}", "a focused text takes the placeholder as an edit that can be undone");
  check(shown.events.length === 0, "the edit reports itself, no second input event");
  const hidden = go(false);
  check(hidden.commands.length === 0 && hidden.value === "a{?name}b" && hidden.events.join() === "input", "a text that cannot take focus still gets the placeholder");
});

section(() => {
  const src = read("about.js");
  const body = handlerAfter(src, "const renderNotes = (box, text, version)");
  class El {
    constructor(tag) { this.tag = tag; this.kids = []; }
    set textContent(v) { this.kids = v ? [v] : []; }
    get text() { return this.kids.map((k) => (typeof k === "string" ? k : k.text)).join(""); }
    get lastChild() { return this.kids[this.kids.length - 1]; }
    append(...n) { this.kids.push(...n.filter((x) => x !== "")); }
  }
  const box = new El("box");
  run(`((box, text, version) => ${body})(box, text, "");`, {
    box, document: { createElement: (tag) => new El(tag) },
    text: "- **First** point that\n  goes on\n- Second\nPlain line\n  more of it",
  });
  check(box.kids.map((k) => k.tag).join() === "ul,p", `one list, then one paragraph (got ${box.kids.map((k) => k.tag).join()})`);
  check(box.kids[0]?.kids.map((k) => k.text).join("|") === "First point that goes on|Second", "a wrapped bullet stays one bullet");
});

section(() => {
  for (const [file, open, close, id] of [
    ["management.js", "export async function openCompareView(", "export function closeCompareView(", "compare-modal"],
    ["theme.js", "export function openThemeEditor(", "export function closeThemeEditor(", "theme-modal"],
  ]) {
    const src = read(file);
    check(extractBlock(src, open).includes(`rememberOpener($("${id}"))`), `${id} remembers what opened it`);
    check(extractBlock(src, close).includes(`hideRestoringFocus($("${id}"))`), `${id} gives the focus back`);
  }
  check(read("about.js").includes("const closeAbout = () => hideRestoringFocus(aboutEl);"), "About gives the focus back with every way of closing it");
  check(/closeCtx\(\);\s*if \(ctxOpener\?\.isConnected\) ctxOpener\.focus\(\);/.test(read("manager.js")), "Escape on the media menu returns to the tile");
  check(read("editorRotate.js").includes('del.title = t("delete");'), "the delete button of a rotating entry has a tooltip");
});

const finished = require("../finish_guard.js")();
Promise.all(pending).then(() => {
  for (const p of problems) console.log("FAIL " + p);
  finished();
  console.log(problems.length ? `${problems.length} problem(s)` : "editor leads: clean");
  process.exit(problems.length ? 1 : 0);
});
