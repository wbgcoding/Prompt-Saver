// Editor kernel: the state the editor parts share. Parts read these bindings and change them only
// through the setters below.

// Bumped by openModal/closeModal. An async pick/preview started for one editor session
// (pickReplacementMedia, replaceFile) captures it before its awaits and rechecks after:
// modalState alone is not enough, since closing and opening a different prompt leaves it just
// as truthy and a slow reply from the old prompt would land in the new editor.
export let modalSession = 0;
export let modalInitial = ""; // snapshot of the open modal's content (unsaved-change guard)
// The editor shows a short colour row first. Reset by openModal, set by "More colors".
export let colorsExpanded = false;
// Replace layout: the rendered pane stands in for the textarea until the user clicks
// into it. `mdEditing` is that moment: everywhere else the prompt reads as Markdown.
export let mdEditing = false;
export let mdLastText = null;
// The placeholder bar shows when the text holds a placeholder, or once the user asked for
// it with the link under the text. Once shown it stays until the editor closes, so it
// never jumps away while a token is being typed.
export let varsRevealed = false;

export function bumpModalSession() { modalSession++; }
export function assignModalInitial(v) { modalInitial = v; }
export function assignColorsExpanded(v) { colorsExpanded = v; }
export function assignMdEditing(v) { mdEditing = v; }
export function assignMdLastText(v) { mdLastText = v; }
export function assignVarsRevealed(v) { varsRevealed = v; }
