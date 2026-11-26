# Changelog

All notable changes to **Prompt Saver**. Download the latest version from the
[releases page](../../releases/latest).


## 3.2.0 (unreleased, provisional number)

A maintenance release: a full pass over the code fixed many small faults in
saving, backups, recordings, the editors and the installer.

### Added

- **Recordings manager.** The recording folder row in the Expert menu and the record button's
  right-click menu open a window with a preview tile for every recording, sorting by date, size,
  length or name, filters for format, age, size and length, and a search by name. A click shows a
  recording large in the same window, where it plays, with buttons to edit, copy, open in the player,
  export, show it in its folder or delete it, and arrow keys to step to the next one; a right-click menu
  offers the same, and several selected recordings can be exported or deleted together. Deleted files wait
  in "Recently discarded" and can be restored. This replaces the old "Clean up" dialog.
- **Screenshots manager.** The same window also lists the screenshots you saved, with the app each
  one was taken of. Open it from the screenshot button's right-click menu, the screenshot folder row
  in the Expert menu or the screenshots row of the storage overview in the backup manager. Clicking a
  screenshot shows it large in the same window, with buttons to edit, copy, show in folder or delete; deleted ones wait in "Recently discarded".
- **Offline dictation with Whisper.** Voice input can use a local Whisper model instead of Microsoft's
  online recognition, so no audio leaves the PC. "Recognition" in the Expert menu switches the engine,
  "Whisper models…" opens a manager that marks the model suited to your PC, asks once before a download,
  shows its progress and lets you switch between models or delete one. The first download turns the
  local engine on. While you speak a preview of the sentence appears and grows about once a second,
  and Whisper replaces it with the finished text a moment after each pause; the microphone can be chosen, the microphone button's right-click
  menu offers the engine, the microphone and the model manager too, and a processor without AVX2 is
  told so instead of failing.
- **French.** French is now available as a UI language, including the installer,
  the tray menu, voice commands and the sample library.
- **Quick voice settings.** Right-click the microphone button for quick voice
  input settings.
- **Screenshot from the command line.** `prompt-saver screenshot` opens the
  region selection at once, in the running app or, if it is not running, in a
  freshly started one that stays in the tray.
- **Open an image from the command line.** `prompt-saver edit-image <path>`
  opens a png, jpg, bmp, webp or gif file in the screenshot editor, in the
  running app or in a freshly started one that stays in the tray. Nothing is
  saved until you save in the editor.

### Improved

- **Zoom in the manager's large view.** A screenshot or recording shown large can be zoomed with the
  mouse wheel around the pointer and moved by dragging; a double-click switches between fit and
  actual size, and the keys +, - and 0 do the same.
- **Tidier tiles in the manager.** Under the file name each tile shows the date and time, and below
  that the size and resolution, each on its own line, shortened instead of wrapped when too long.
- **Dictation stops later and says so.** The pause before dictation stops by itself is now 30 seconds
  by default and can be set up to 10 minutes.
- **A sound when dictation starts and stops.** A short soft rising pop plays once the microphone is
  really listening and a falling one when listening ends, by hand or on its own, so you always know
  whether it is recording. The expert menu switch "Sound when dictation starts and stops" (also in
  the microphone button's right-click menu) turns both off, for example for meetings.
- **A pulsing dot where the dictated text will land.** While the local engine is still working on a
  phrase, a small dot pulses at the spot in the field where the text will appear and disappears as
  soon as the text is there.
- **Readable notice after a window grew during recording.** The message is now short and uses the
  full width of its card, with the button on its own line below. Any message with a button stays
  20 seconds and never disappears while the pointer rests on it.
- **Choose the area before reading an image file.** Right-clicking the text recognition button and
  picking an image now opens it in a crop view first, so only the area inside the frame is read (the
  whole image if you leave the frame alone). The Expert menu switch "Choose the area before reading
  an image file" turns the step off.
- **Editor text follows the tool panel.** While you type a text in the screenshot editor, the box
  shows the chosen size, colour, background and outline, and using the panel no longer closes it.
  A selected text takes every change from the panel (size, colour, background, outline) as one
  undo step per change, and the panel shows the values of the text you select.
- **Crop tool is easier to spot.** The crop button has a new icon that no longer looks like a close
  button, and a hint under the image explains how to crop until the first drag.
- **Editor handles sit outside the image.** The handles of the crop frame and of a selected
  rectangle or ellipse are drawn just outside the picture, so they no longer cover the
  image or get cut off at its border.
- **Statistics period.** The usage statistics have a period choice (last 7 days, last 30 days,
  last 12 months, all time) that sets the most used and never used lists, the chart (per day,
  per week or per month) and a new "Copies in this period" figure. While the statistics are on,
  copies are also counted per day and kept for 400 days, independent of the copy history.
- **Composer tool buttons stack.** The tool buttons next to the text box stack into rows when the box grows,
  so the text gets more width. They only stack once the text stays tall in the wider box as well, so
  typing near a line break no longer makes them jump back and forth, and the clear X of the text box
  stays centred at every icon size.
- **Folder tiles show their members.** A folder in the grid now draws its members as small cards in a
  2x2 or 3x3 grid (their colour or picture and, where there is room, their name; "+N" beyond nine)
  with a small count badge in the corner, instead of one big number and a row of dots.
- **Available tags in the editor.** The quick-add row in the prompt editor now lists every tag the
  tile does not have yet (most used first, 12 at a time with a "+N more" chip) instead of only the
  three most used.
- **Rotation off on a new installation.** A fresh install starts with rotation
  switched off (Expert menu, Rotation); existing installations keep their
  setting, and the sample library no longer holds a rotating tile.
- **Composer buttons reordered.** The order is now Screenshot, Recording, Text
  recognition, Pipette, File, Voice input; dictation is now called Voice input
  everywhere.
- **Save as new entry.** In the version list, right-click a version to keep it
  as a new entry; the extra button next to Restore is gone.
- **Save from the discard prompt.** Closing the editor with unsaved changes
  now offers Save next to Discard and Keep editing.
- **Shorter version list.** The editor shows the newest three versions; a
  button below shows the rest in a scrolling list.
- **Clearer backup manager.** Backups are grouped into Overview, Schedule, How
  many to keep and Password, with the four backup actions in one row.
- **More usage figures.** The statistics show favorites, prompts used at least
  once, archived prompts and copies today, in 30 days and in total, plus a chart
  of the copies per day and the most used tools.
- **Tidier System section.** Check for updates and the version sit on the left,
  automatic updates on the right, with About and Expert menu below.
- **New pin icon.** The always-on-top icon is redrawn and no longer looks cut
  off at the top.
- **FFmpeg 9.1.** The installer ships, and the portable version downloads, FFmpeg 9.1 instead
  of 9.0.1. A copy of the older build that an earlier version downloaded keeps working.

- **Dictation menu.** The "Models" button sits right next to the engine choice when Whisper is
  selected, and the reset buttons are as large as in the expert menu.
- **Faster everyday work.** Images open faster in the editor, the grid and library repaint once
  for many arriving pictures, drawing on large screenshots stays fluid, resizing a desktop folder
  writes the settings once on release, and the library, copy history, launcher and tray load
  their data in parallel.

### Fixed

- **No white field after starting in the tray.** When the app starts minimized with Windows, its
  hidden main window now waits beside the screen it belongs to instead of on it, so it can no longer
  leave an empty white rectangle there. Opening the app still brings it back at its usual place.
- **Typing with an input method.** Confirming a word with Enter in a Japanese, Chinese or Korean
  input method no longer saves, submits or closes the field at the same time.
- **Batch delete clicked twice.** Deleting the selected prompts in the library can no longer be
  started a second time while the first run is still going.
- **Text recognition keeps your edits.** A new result added to an open text recognition window you
  had already edited is appended below your text instead of replacing it.
- **Backup rotation.** When old automatic backups are removed, the oldest go first, also when
  more than nine were taken within the same second.
- **Moving the data folder.** A new data folder inside one of the current media folders is refused,
  also when it already holds a library, since those folders are removed after the move.
- **Microphones with 24-bit or 8-bit audio.** Recordings from such devices now carry their sound
  instead of silence.
- **Global search while editing.** Ctrl+K no longer opens the search over an open prompt editor.
- **Updates on a standard account.** When Prompt Saver is installed for all users, a standard
  account no longer installs a second copy when it updates: the release page opens so the new
  setup can be run as administrator.
- **Statistics after a restore.** Restoring a backup made before any copy was counted no longer
  leaves the 7-day, 30-day and 12-month periods empty although the restored history has copies.
- **Recording finished during a question.** A recording that finishes while the "discard after
  copy" question is open is no longer closed and partly thrown away when you answer it.
- **Typed text stays put.** Saving a new prompt from dropped text, a text recognition result, the
  clipboard history or an empty grid cell no longer empties the text you were typing in the main window.
- **Tray menu on several screens.** With screens at different scaling, the tray menu could open
  too large and drawn at the wrong size; it now always matches the screen it opens on.
- **Video editor after a fresh install.** The installer now also ships ffprobe, so recordings
  open in the video editor and show their length right away instead of waiting for a download.
- **Video editor keyboard.** Enter and Space on the focused "Original" button now toggle the
  original view, and the shortcut list shows Shift+Left and Shift+Right as a one second jump.
  Space plays and pauses again right after a mouse click on any toolbar button.
- **Video editor copy notice.** Opening a recording in a freshly started editor window no longer
  flashes the raw text key instead of "You are working on a copy".
- **Video editor bars.** Very short overlay and cut bars now have edge handles as well, so their
  start and end can be dragged. The "Original" badge no longer pushes the show-original button to
  the left when it appears.
- **Video editor export.** A file name that is too long (more than 200 characters with the
  extension) is refused with a hint instead of failing at the end, and an export error without a
  known code no longer ends in "(Code ?)".
- **Video editor image overlay.** Adding an image overlay with a file that is not a picture now
  shows a message and adds nothing.
- **Voice input failures are no longer silent.** When dictation ends without hearing anything, a
  message names the Windows default microphone it listened to and opens the sound settings. A
  missing internet connection, a blocked or unavailable microphone, sound that is too quiet or noisy
  and an unsupported language each get their own message. Each session also leaves a short
  diagnostic entry in the error log (status codes and device names, never any recognised text).
- **Window screenshots without a border.** A screenshot of a window no longer carries a black
  or grey edge: the invisible resize border and the thin outline are cut off, and on Windows 11
  the rounded corners are transparent in PNG and WebP files (JPEG and BMP keep the pixels that
  were there). The highlight in the screenshot overlay matches the result.
- **Window screenshots keep the title bar.** Window screenshots always include the title bar,
  also when the window is not covered.
- **Editor close button after a new screenshot.** A close question left over from a previous
  screenshot can no longer make the close button of the next one do nothing.
- **"Only changed" in the expert menu.** A setting you reset while the filter is on now stays in
  the list until you change the view, instead of disappearing the moment it is back at its default.
- **Underscores in the Markdown preview.** Names such as `snake_case` or
  `{?first_name}` keep their underscores instead of turning into italics.
- **Text in pictures with typo search off.** The library search finds text
  inside attached pictures also when typo-tolerant search is switched off.
- **Context menu in an open folder.** Right-clicking a tile inside an open
  folder showed the menu behind the folder; it now opens on top, and a double
  right-click opens the editor like on any other tile.
- **Data and backups.** Undoing a cleared copy history no longer counts the
  copies twice, an undone delete gets a new id when its old one is taken again,
  a selective backup restore keeps the journal, a restore with neither scope
  box checked does nothing, a failed backup unpack leaves no staged copy
  behind, and moving the data folder to another drive no longer re-imports the
  old store or loses files when the move fails.
- **Saving under load.** Window positions, pill positions and the tray menu no
  longer wait on or lose changes while the store is busy, a failed prompt save
  shows the real error, and prompt names are trimmed on import and restore like
  in the editor.
- **Recordings and dictation.** Silent microphone stretches are kept, the
  microphone tail is written before the file closes, the time estimate counts
  the microphone track, the recording bar stays put while minimized, a region
  on the first monitor records the right screen, speech keeps dictation
  from timing out, and dictation in the Markdown editor keeps writing when you
  switch to another window.
- **One trash for discarded recordings.** Discarded recordings and camera
  clips now all go to one folder inside the recordings folder; an older trash
  in the data folder is moved there once.
- **Cleanup keeps backup files.** The unused-files cleanup no longer deletes
  attachments that a kept backup snapshot still needs.
- **Editors, part two.** In the screenshot editor a dragged text box keeps the
  arrow keys, Escape first deselects a shape, sliders and check boxes keep
  their keys and an open shape menu blocks undo behind it. In the video editor
  key presses inside a cut stay out of the export, Fit works on very long
  clips and arrow keys stay with an open colour picker or menu.
- **Data folder and passwords.** Moving the data folder into the old backups
  folder is refused, the backup password counts as set only when it can still
  be read, and a recorded window on a second monitor is found by its whole
  area.
- **Faster large libraries.** Opening the library with thousands of prompts
  is much faster.
- **Screenshot and video editors.** Enter in crop mode and Tab with a popover
  open work again, scrubbing stops when the mouse is released outside the seek
  bar, the still-frame button stays off without ffmpeg, a zero opacity halo
  stays invisible, a covered window that was maximized is maximized again after
  the shot, and the snip overlay gets focus when it returns with an error.
- **Main window and floating buttons.** A floating button whose video fails to
  load still gets a size, folders grow when dragged out at the left or top
  edge, hotkeys accept the plus key, global search returns focus where it
  started, the compare view ignores double clicks, the crash draft stays
  unless you choose Discard, the Data export buttons wrap instead of
  overlapping, and a choice placeholder in the fill-in window shows a drop-down
  arrow like every other list.
- **Updates and installer.** Skipping a version keeps the update notice when
  saving the choice fails, silent installs refuse a downgrade, and the app
  starts with its original command line after installing WebView2.
- **Prompt file imports.** Importing a prompt file now tells you how many links
  to files on other machines were removed, as a backup restore already did.
- **Settings dialog and expert menu.** Resetting the expert menu keeps the
  longer retention windows, a category reset shows the same notices as a single
  switch, resetting the scale or secret timeout updates the open dialog and
  grid, a refused hotkey clear keeps its old text and says why, the password
  eye button follows its state, and shortcut tooltips are translated.
- **Import and clipboard inbox.** The import previews take keyboard focus and
  give it back, a failed clipboard inbox read shows the error instead of
  "nothing to clean up", and a batch export into the recordings folder no longer
  writes over its own sources.
- **Recording.** Escape or the toast's Cancel button stops the start countdown,
  and the language update notices open the manage dialog, with the snooze under
  "Later".
- **Restoring a backup.** A restore made right after a failed save no longer reverts to the old
  library or settings on the next start.
- **Recovered drafts.** Closing the editor on a draft recovered after a crash now asks before the
  recovered text is thrown away.
- **Dropping text on the window** opens a new prompt with that text instead of replacing what you
  were typing in the text box.
- **Tile pictures** that finished loading while a tile was being dragged now appear once the drag
  ends.
- **Hotkeys with Shift or AltGr** (for example Ctrl+Shift+1, or Ctrl+Shift+7 on a German keyboard)
  are recorded as the key you pressed and fire as recorded.
- **Arrow keys in the grid** skip archived prompts that are not shown, so Enter never copies a hidden
  one.
- **Expert menu.** Resetting all options keeps the first-run tour and open panels as they were and
  brings per-prompt hotkeys and the floating buttons back at once; the fixed placeholder values list
  hides while placeholders are off.
- **Floating buttons and folders** pick up a new tile font or text size at once.
- **Screenshot editor.** Redo after resizing the image and undoing later shapes no longer brings
  back shapes that were undone.
- **Two recordings in a row.** A recording that arrives while the result of the previous one is
  still open saves the earlier one first and says so, instead of leaving it behind.
- **Video editor.** Redo after many edits no longer locks earlier edits for good, and a video opened
  from another folder keeps that folder as the export default after ffmpeg was downloaded.
- **Batch export** started twice from the recordings manager no longer stacks two dialogs.
- **Dictation** stops when you click stop right after it started hearing you.
- **A second start** of the app can no longer be swallowed by another user's program, and a file
  with an unusual name opened with the app no longer stops it from starting.
- **Installer.** A "Just me" install by a standard user lands in that user's own profile, a portable
  install creates no desktop shortcut and leaves no uninstaller behind, and a build without the
  signing key is no longer reported as up to date.

- **Dictation stopped early.** Words spoken just before a click on Stop are recognised and inserted
  even without a pause first, a quick hotkey restart no longer types the last phrase twice, and the
  word for "literally" now protects a whole command of several words such as "new line".
- **No more freezes during heavy work.** Password backups, saving a prompt with a large attachment,
  saving or copying a large recording, importing a big folder and opening the backup list no longer
  block other actions.
- **Positions after shutdown.** A button or folder moved on the desktop right before a shutdown or
  sign-out stays at its new spot.
- **Startup.** A slow start that shows the window through the safety net restores it maximised when
  it was maximised before.
- **Updates and the editor** leave no downloaded installer and no half copied video in the temp
  folder after a failure.
- **Command line.** Deleting a prompt also removes its saved button size, and changing one first
  stores a version you can restore.
- **Recording.** Stopping a recording can no longer hang, the recording bar appears on the right
  screen for a minimised window, and recording thumbnails in the manager no longer break.
- **Double clicks.** Restore and delete in the library, editor, trash, views, discarded recordings
  and backups now act once, and a prompt deleted elsewhere first closes cleanly.
- **Busy clipboard.** Copies from the library, with placeholders, by hotkey and in a prompt chain
  now say so when another program blocks the clipboard.
- **Library.** It keeps its scroll position and loaded rows when you set a favourite, delete or
  images load, and the delete button stays grey once nothing is selected.
- **Confidential prompts.** Duplicating one no longer writes its text to disk as a draft.
- **Smaller fixes.** Statistics always show the last chosen period, a failed backup content view
  can be opened again, the storage remeasure button waits for its run, a desktop folder no longer
  stays open after a quick open and close, a partial discard undoes only what moved, a replaced
  batch export dialog ignores an old folder pick, an interrupted pen stroke in the screenshot
  editor is dropped, and the list of recent searches always shows the set number of terms.

### Security

- **Portable mode** lets the app's windows read only its own media folders instead of the whole
  folder the exe sits in.
- **Portable mode** also takes only those media folders as the source of attachments and imports.
- **Text recognition of an image file** reads only a file you picked in the file dialog.
- **Language pack installs** start the elevated PowerShell by its full path.
- **Network paths** in imported prompts are never resolved while a prompt is saved.
- **Confidential prompts** are checked against the vault on every copy path,
  and snapshots sealed with another vault key are refused.
- **Video export options** that would write files outside the chosen target
  are refused.
- **Windows tools** such as Explorer and PowerShell are started by their full
  system path, never by a bare name.
- **Export targets** must match the chosen format, and a read-only folder is
  refused before an attachment is copied into it.
- **Imported, restored and synced attachments.** An attachment that an
  imported, restored or synced file names outside the app's folders is only shown or copied after
  you pick it again.
- **Media manager handoff.** Opening a file in the editor or starting a batch export from the media
  manager no longer takes the path, folder or names from a message any window could send; the main
  window asks the app for the ones it resolved itself.
- **Dictation log.** The speech log no longer writes the name of the default microphone, only
  whether one is set.
- **Network paths.** A folder pick, a screenshot delete or replace, the old data folder cleanup and
  the finished video export now reject a network path by its text, before the app touches it, so a
  crafted window can no longer make the app contact a foreign machine and send the Windows sign-in.
- **Attachment previews** show only files you picked, files already attached to a prompt or files
  from the app's own folders, never the app's settings or backups.
- **Saved video editor state** allows again only the files that were trusted when it was saved.

### Removed

- **Favorites view.** The separate grid of starred prompts, its header star, its Settings switch and its
  column cap in the Expert menu are gone. Stars stay: the tile badge and the library's star filter still
  show favorites, and stored favorites view settings are dropped on the next start.
- **Library tile view.** The library stays a list; the Tiles button and its expert settings are gone.

## 3.1.0 (2026-10-31)

New in 3.1: tags, custom themes, folders for grid tiles, view tabs and
floating buttons, self-filling and choice placeholders, a markdown preview with
syntax colors, private notes, per-prompt hotkeys, drag-out into other apps, a
tray quick-copy menu, a screen color picker, a standalone quick launcher,
multi-select in the grid, a trash for deleted prompts, placing one prompt in
several views at once, restoring a backup's data and settings separately,
prompts with rotation, a command line, a screenshot editor, offline text
recognition (OCR), voice dictation, screen recording, a video editor,
and a first-run introduction tour.
Almost everything new is an expert-menu switch, most of it off until you turn it on
(text recognition, voice dictation, screen recording, the video editor and
the introduction tour ship on; the screenshot editor is always on).

### Added

- **A privacy page.** `PRIVACY.md` lists every case in which the app goes
  online, who receives what and how to avoid it; About links to it.
- **Eight more expert settings for things that were fixed values.** A switch
  and a color for the frame around a region recording (it still never appears
  in the video), a choice of what goes between two chained prompts (blank line,
  line break, space or nothing), how many recent searches the search window
  keeps (0 keeps none), how many results the quick launcher lists, and, for the
  video editor, the starting outline width of a new text overlay, the color of
  a pressed key in a new keys overlay and the starting volume of a newly
  inserted video overlay. Every default is the old fixed value.
- **Command line.** `prompt-saver.exe <command> ...` runs the app as a
  command line tool instead of opening its window: list, get, copy, add,
  edit, delete and restore prompts, manage tags and views, search, export,
  import, create/list/restore backups, and read or write one setting. Talks
  to an already running copy over its own channel when there is one, or runs
  alone against the database with no window otherwise, so exactly one
  process ever touches it at a time. Every command takes `--help`, `--json`
  switches its output to machine readable form, and any command that changes
  something is refused without `--yes`. Full list: `prompt-saver.exe --help`.
- **Automation reference.** `docs/automation.md` documents the command line
  for a script or another program: every command's arguments and JSON response
  shape, the error codes, and worked examples. `prompt-saver.exe describe`
  prints the same command list as JSON.
- **Tags**: label prompts with free-form, colored tags. The editor gets a chip
  row with type-ahead over existing tags and a per-chip color popover; the
  library gets a filter row above the results (multi-select, switchable between
  matching all or any of the picked tags) that combines with search and the
  other filters, plus a small manager to rename, recolor or delete a tag
  everywhere at once, with a usage count per tag. Tags travel with TXT and CSV
  exports. The copy history gets its own tag filter alongside its type and
  color filters, same picking logic as the library's.
- **Custom themes**: build your own theme on top of any of the 7 built-in
  ones: a palette button beside the theme dropdown opens an editor with a color
  input per themable value, grouped by background, surfaces, text and accent,
  with a live preview while you edit. Saved themes appear in the dropdown under
  a separator, and the floating buttons follow them too.
- **Drag a tile onto a view tab**: files it into that view; hold Ctrl while
  dropping to copy it there instead, so it stays in both. A target with no room left refuses the whole drop and says how many cells
  are missing.
- **Self-filling placeholders**: `date`, `time`, `datetime`, `weekday`,
  `clipboard` and `uuid` fill themselves in on copy, with no dialog; a prompt
  mixing them with your own placeholders only asks for yours. Date and time follow
  the app language, with the format switchable in the expert menu. The editor
  lists all six as insertable chips with a one-line explanation each.
- **Choice placeholders**: write `{#{tone|formal,casual,witty}#}` and the copy
  dialog offers a dropdown instead of a text field, remembering your last pick.
- **Markdown preview**: the editor shows the prompt rendered: headings, lists,
  quotes, rules, emphasis and fenced code blocks. It is ONE field, not two: the
  rendered view stands where the text field was and hands it back the moment you
  click into it, in the same box, at the same size. Code blocks are syntax-colored
  for JavaScript, TypeScript, Python, HTML, CSS, JSON, SQL, Bash and Rust.
- **Private notes**: a collapsible notes row on every prompt for context you
  want to keep but never copy. Notes show as a dimmed section in the tile
  tooltip, are found by the library search, and travel with TXT and CSV
  exports, but never reach the clipboard through any copy path.
- **Per-prompt hotkeys**: give a prompt its own global key combination that
  copies it from anywhere, even with the app in the tray, and optionally pastes
  it straight away. Conflicts with the app hotkey or another prompt are refused
  in the editor. A tile with its own hotkey carries a small keyboard badge, on
  by default.
- **Drag-out**: hold Ctrl and drag a tile, a library row or a floating button
  into any other app to drop its text there. The key is switchable, and a second
  switch swaps the two gestures so a plain drag leaves the app and the key moves
  the tile instead.
- **Tray quick menu**: the tray icon's menu can list your recently used and
  your favorite prompts; clicking one copies it without opening the window. It
  draws as a rounded, themed window in the Windows 11 style instead of the
  plain system popup; an expert-menu switch falls back to the plain menu. How
  many characters a prompt name may use before it is cut off is also tunable.
- **Floating-button folders**: drag one floating button onto another and they
  merge into a folder button showing up to four mini previews and a count. Click
  it and it opens in place into a small grid; drag a member out to free it
  again, and the folder dissolves when one is left.
- **Color picker**: a pipette next to the screenshot button freezes the screen
  and shows a magnified pixel grid with a live readout; click to copy the color
  as hex, rgb or hsl. Nothing is saved; the value only goes to the clipboard.
- **Grid folders**: drop one tile onto another and both move into a folder in
  that cell. The folder shows a preview of what is inside, opens its contents in
  a small grid, and hands a prompt back to the layout when you drag it out.
- **Allow multiple instances** (expert menu, off by default): opens the door to
  running the app more than once at the same time, for example against two
  different data folders side by side. Off keeps the usual behavior: a second
  launch just brings the first window forward. Takes effect after a restart.
- **Quick launcher**: the global hotkey (**Ctrl+Alt+P** by default) now opens a
  small standalone search window instead of the main library: type to fuzzy-find
  a prompt by name or text, press Enter or click to copy it instantly. A fresh
  install starts with the hotkey already bound; an existing one keeps whatever
  you already had, including turned off.
- **Multi-select in the grid**: point at a tile to reveal a checkbox in the
  corner; once anything is checked, every tile shows one. A toolbar appears
  above the grid to recolor, move to another view, or delete everything you
  picked at once.
- **Trash**: deleting a prompt now moves it to a trash instead of removing it
  right away. Restore it or delete it forever from a dialog in the expert
  menu's Data group, or let it clear itself automatically after a retention
  period you choose (30 days by default, or never).
- **Prompt in multiple views** (expert menu, off by default): right-click a
  tile and pick which other views should also show it. It stays the same
  prompt everywhere: editing it in one view updates it in all of them.
- **Restore data and settings separately**: restoring a backup now offers two
  checkboxes instead of an all-or-nothing swap: bring back your prompts
  without touching your current setup, or the other way around. Importing a
  `.psb`/`.json` backup file gets the same choice.
- **Rotation**: a text prompt can hold a list of texts instead of one;
  each copy serves the next rotation text, in order or shuffled, and a small badge on
  the tile shows the position. The editor turns the text field into a numbered
  list with a mode switch and a "from the start" reset. Entries survive
  export/import, backups, Markdown-sync and version history, and the library
  search finds a match inside any entry, not just the first. An eligible entry
  (2+ items, no image/file) can also rotate on every real paste instead
  of only on copy: a per-tile switch in the editor or a tile's right-click
  menu, tunable session timeout and timing window in the expert menu, and a
  toast instead of a loop if pasting happens too fast too often.
- **Markdown folder sync** (expert menu, off by default, beta): mirrors every
  prompt as its own readable `.md` file in a folder you pick: a short header
  with name, color, tags and notes, then the text. Edit a file by hand or with
  another tool and the change comes back a few seconds later (the poll interval
  is tunable in the expert menu). The header also
  carries where the prompt sits (view, grid cell, grid folder and pill folder),
  so a second machine reading the same folder reproduces the arrangement,
  creating a view or folder it does not know yet by name. An attached file, icon
  or PDF page travels as a path reference, never as data; a screenshot pasted
  straight into a prompt has no path and stays in the database. Switching the
  feature on takes a backup first, and the folder is written the moment you pick
  it. **The files are plain text** (the database is not), so keep anything
  sensitive out of a folder other people or other services can read. The folder
  is `prompt-saver-sync` next to your data unless you pick another one, and
  picking another one asks whether the old folder should be deleted: that delete
  only ever removes the files this app wrote itself, never a sub-folder, and
  stops without touching anything if a file it did not write is in there. A file
  is read once it has stopped changing, so a half-written file is never imported;
  an unreachable folder pauses the sync after five failed rounds instead of
  retrying forever, and the folder row shows the last round, the number of files
  and why it is paused. When a prompt and its file changed at the same time,
  neither version is lost: the one that is replaced is kept, in the prompt's
  version history or as a conflict copy beside the file.
- **An About dialog**: a button beside Check for updates opens the current
  version and a link to the project page.
- **A real help search**: searching now matches several words in any order,
  ranks title hits above body hits, highlights the matching words, shows which
  chapter each result belongs to, and collapses results down to one line each
  so a broad search stays scannable instead of a wall of expanded text.
- **Diagrams in the help window**: five small hand-drawn diagrams (the way to
  copy a prompt, the three folder kinds, a placeholder's parts, the video
  editor timeline, a chain of steps) next to the articles they belong to,
  drawn in the current theme's own colors instead of a screenshot that would
  go stale with the next redesign. Off switches back to text only.
- **Real button icons in the help text**: wherever an article names a button
  (screenshot, record, OCR, microphone, library, theme editor) the sentence
  now shows that button's actual icon, read live from the button itself so it
  always matches, instead of only the word.
- **Twenty-one settings that were fixed constants are now expert values**: the
  color-history swatch size, the color-picker loupe grid size, screenshot
  quality and an optional capture delay, the rotation tooltip preview
  length, the Markdown-preview and
  syntax-highlight size caps, the version-history diff word cap and preview
  length (with a switch to turn the word diff off entirely), the drag-vs-click
  distance, the prompt box's max height, popover edge padding, the toast width
  and position, dialog max height, the library search delay, the copy-history
  window width, the tag-filter popover's column count and sort order, how long
  a confirm button stays armed, and the background update-check interval.
- **A screenshot editor** (always on): every capture opens for editing before
  it reaches a tile, the clipboard or a folder. Thirteen tools: crop, pen, marker,
  highlighter-style multiply blend, line, arrow, rectangle, ellipse, text, a
  self-numbering step marker for annotating instructions, pixelation, a
  focus area that dims everything outside a chosen area, and a hand tool to pan
  around while zoomed in (also reachable by holding Space or the middle mouse
  button) for pixel-precise work on a large capture. The crop tool shows a
  directional resize cursor at each handle and a move cursor inside the current
  selection. Full undo/redo, an eyedropper, live width×height while dragging a
  crop or shape, snapping to the image edges and center, nudging the
  last-placed mark with the arrow keys, and holding **V** to peek at the
  unedited shot. A resize action changes the image's actual pixel size (width,
  height or percent fields, presets for 25/50/200% and "fit 1920 wide") as an
  undoable step of its own, with a halving-step downscale for readable text and
  an expert setting to pick sharp/nearest-neighbour resampling for pixel art.
  Every edit reaches the clipboard on its own a moment later, without filling
  the Windows clipboard history. A bottom bar offers Save as, Save as button,
  New screenshot and Close. Close (also Esc and Enter) keeps the result: it
  copies the edited image and re-saves it to the screenshot folder if that
  setting is on; an untouched shot stays exactly as captured.
- **Text recognition (OCR)** (expert menu, on by default): pull editable text
  out of a screenshot or an image file, fully offline through Windows' own
  recognizer. The composer button grabs a new screenshot on a click and reads an
  image file on a right-click. The result opens in an editable dialog
  with the detected language and character count, ready to copy or create as a
  new prompt. Small on-screen text is enlarged before recognition so it reads
  reliably, wrapped lines can be joined back into paragraphs, and the result can
  copy itself to the clipboard automatically, all three tunable in the expert
  menu, along with which installed language to use. Missing a language pack? A
  "Manage text recognition languages" dialog lists everything Windows can recognize, installed or
  not, with the download size right on the button so nothing downloads blind;
  picking one walks through Windows' own installer, asking for administrator
  rights exactly once and explaining why beforehand. On systems where Windows
  demands administrator rights even to list the packs, the dialog says so and
  offers to run that listing elevated; it only lists, it installs nothing.
  Installed packs can also be kept current automatically, with a quiet,
  cancelable notice when one needs an update.
- **Voice dictation** (expert menu, on by default): a microphone button next
  to the composer and in the editor turns speech into text through Microsoft's
  online speech recognition, which receives your audio while you dictate and
  only runs after you agree. Text streams in as it's recognized; click the button
  again, press Escape, or save/close the editor to stop. A spoken vocabulary
  of punctuation and formatting commands ("comma", "new line", "new
  paragraph", …) turns into real characters, capitalization follows
  automatically after a sentence or paragraph break, and saying "literal"
  before a word types it instead of triggering it as a command, all
  tunable, and all localized to each of the 11 UI languages. Interim
  results, auto-capitalization, a silence auto-stop and a hard time cap are
  each their own switch; insertion position (cursor or end), the recognition
  language and a global hotkey (delivering to the focused field, the
  clipboard, or pasted directly) round it out. Missing a language pack opens
  the same language dialog OCR uses (opened by "Manage dictation languages"), shared install and elevation
  flow included.
- **Introduction tour** (expert menu, on by default): a four-step walkthrough
  on first launch, opened right after the example prompts are seeded so step
  two already has a tile to point at: what the app is and that your prompts
  stay on this computer, how to save and use a tile, organizing tiles and views,
  then the library and search. It changes no setting. Step-by-step dots,
  ←/→ and Enter to navigate, Esc or "Skip" to leave any time; either asks to
  confirm first. Reopen it later from the settings dialog or the expert menu;
  a data-folder or WebView2 prompt on first launch always wins, and the tour
  just waits for the next one.
- **Start a chain directly from a tile**: hovering a text prompt now shows a
  small chain icon next to its selection checkbox; clicking it starts a chain
  with that tile as the first entry, skipping the header button. Switchable
  off on its own in the expert menu (on by default). The icon can also be
  switched to stay dimly visible all the time instead of appearing only on
  hover, brightening on hover or keyboard focus either way.
- **Screen recording**: a record button next to the screenshot button opens the
  same picker overlay: click a window, drag a region, or click empty desktop
  for the whole screen. An optional countdown precedes capture, and a small
  floating control bar (elapsed time, live file size, Pause/Resume, Stop,
  Discard) follows a moved window and is itself never part of the recording;
  two optional global hotkeys and the tray menu can also stop or pause/resume
  it, live only while a recording is actually running. System audio and
  microphone audio both record on by default, each as their own track; the
  microphone track is captured but not mixed in audibly until you bring it in
  yourself, from the video editor below (turn microphone capture off in the
  expert menu if you would rather it never record at all); unplugging the
  microphone mid-recording keeps picture and system audio going and just marks
  that track as lost. Stopping offers Save, Save as…, Copy, Edit or Discard;
  Save and Copy share one recording folder (changeable in the expert menu or
  right from the dialog). MP4 (H.264) is what gets written while recording;
  three quality steps (Small/High/Lossless) and an optional WebM, AVI, MOV,
  MKV, animated WebP or APNG format convert it afterward through ffmpeg
  (offered as an inline download when missing); GIF, WebP and APNG are
  capped at 30 seconds and carry no audio. A failed or canceled conversion
  always falls back to the untouched original recording, and a write error (for example a full disk)
  stops the recording cleanly and keeps whatever was captured so far. If the
  recorded window closes on its own, the recording stops automatically. A
  recording that never reached its own stop path (a crash, a forced shutdown)
  is removed automatically once it clears a grace period, both adjustable in
  the expert menu alongside a manual clean-up action.
- **Video editor**: opens from a recording's own result dialog or from any
  video prompt's right-click menu, in its own window with a live preview and
  no processing until you export. Trim and cut (when nothing else changes, the picture is copied without
  re-encoding and the cut starts at the nearest earlier keyframe; a recording with
  both sound tracks on gets them mixed into one AAC track), crop, change speed, fade in/out, resize (width/
  height/percent fields, an aspect-ratio lock, and presets from 4K down to
  25%; a preset larger than the source enlarges it and says so), and overlay images, freeze-frames, text, pixelation or a
  focus area anywhere on a zoomable filmstrip-and-waveform timeline. The preview itself zooms with the
  scroll wheel (up to 8×) and pans by dragging (the middle mouse button
  always, the left button once zoomed in), for placing a small overlay
  precisely on a large recording. A few export presets (unchanged quality, a
  smaller size for chat, an animated GIF) remember your last choice. Export
  format also reaches beyond MP4, WebM and GIF to AVI, MOV, MKV, animated
  WebP and APNG, each with a one-line note on what it's for; GIF, WebP and
  APNG never carry audio, warn past ten seconds and get their long side
  capped, since all three grow large fast. Undo/redo covers every edit,
  capped by an adjustable limit.
- **Every value a screenshot or video editor sets automatically when it opens**
  (stroke width and color per drawing tool, the video editor's start tool,
  starting tab and default font, and more) now has its own expert-menu row
  for the default, alongside a new row for the video export folder (which
  already remembered your last choice; it just had no row of its own before).
- **The video editor now remembers unfinished cuts and overlays.** Closing it
  with something not yet exported offers to pick up right where you left off
  the next time you open the same recording; declining discards the saved
  state. Kept for 30 days by default (adjustable, zero keeps it forever) and
  cleaned up automatically once the recording itself is gone.
- **The video editor can now insert another video, not just images.** "Add a
  video" offers it either as a new overlay kind (its own rectangle, time
  range and volume, muted by default, playing once or on repeat) or as a
  whole extra section spliced in at the start, the end or the current
  position. Two files rarely share a resolution, frame rate or sound format,
  so every inserted section is matched to the main video's own values first;
  a section with no sound of its own gets silence instead of shifting
  everything after it. Each extra source is checked once when picked, up to
  a small fixed number per project, and stays visibly marked as missing if it
  is later moved or deleted.
- **Open an existing file in the editor.** Right-click the screenshot or
  record button, or an image/video attachment in the library, for "Open a
  file in the editor". One file dialog covers both kinds; the file's own
  content decides which editor opens, not its extension, so a video saved
  with a picture extension still opens the video editor. The editor always
  works on a copy, never the original, and saving asks where to put the
  result, starting in the original file's own folder. A file past a
  configurable size is rejected before it loads.
- **The expert-menu search now also finds a hit outside the expert menu**:
  the normal settings page, the toolbar's grid-size control, the library's
  sort order, or a setting in the backup manager. A match appears in its own
  section with a small badge saying where it lives; clicking it opens the
  right place and briefly highlights the row.
- **Search everything**: a magnifier icon in the toolbar, or Ctrl+K, opens
  an overlay searching prompts, copy history, attachments, views, settings
  and help all at once, each in its own group with up to five hits and a
  "show more". Arrow keys move the highlight across group boundaries; Enter
  runs the fitting action for whatever is highlighted. The field remembers
  the last five searches. Expert menu switch, on by default, with a value
  for how many hits each group shows.
- **Demo mode**: an expert-menu switch swaps the whole window to a bundled
  sample library covering most features at once (prompts with and without
  an image, a prompt with rotation, a placeholder, tags, a favorite, two views,
  a folder, an attachment and a video), never touching the real data.
  Rebuilds the sample library fresh every time and restarts into it. A
  permanent marker stays visible while it is on; switching back asks first,
  since anything changed during the session is discarded. The same sample
  library is also the source for the help window's picture and for
  `docs/screenshot.png`.
- **Duplicate a shape or overlay**: right-click a rectangle, ellipse, line,
  arrow, focus area or pixelation in the screenshot editor, or an overlay's row
  in the video editor, for a menu to duplicate or delete it. A duplicate keeps
  the same values and time range and is offset slightly so it is easy to spot
  next to the original; the offset is adjustable. The video editor also
  remembers the last color, thickness, opacity and font size used for each
  overlay kind and starts the next one of that kind from it, across restarts
  too, with an expert switch to turn that off again.
- **Snapping while dragging, in both editors.** A shape (screenshot editor) or
  a crop box or overlay (video editor) now snaps to the image or frame edges,
  its center in both directions, and the edges and center of every other shape
  or overlay already placed. A thin accent-colored guide line marks whichever
  line it caught, gone again the instant the drag ends. Holding Alt turns it
  off for that one drag; each editor keeps its own on/off switch, sharing one
  distance setting between them. The screenshot editor already snapped to the
  image edges and center before this; it now also catches other shapes.
- **Text outline, in both editors.** The text tool's background is now a
  choice of none, a solid plate or an outline, so white or light-colored
  text stays readable on a light background too. Plate was the only option
  before; an expert setting picks the default and the outline width,
  and its color, black or white, follows the text color for the best
  contrast.
- **Move a selected shape or overlay with the arrow keys.** Holding Ctrl
  resizes it instead of moving it, and Shift takes a bigger step; both step
  sizes are expert settings shared by every place that uses them. In the
  video editor this only applies while something is selected, since the
  arrow keys normally step through frames there; comma and period take over
  that job for as long as it is selected, and a short line above the
  transport controls always says what the arrow keys currently do. Escape
  deselects and hands the arrow keys back.
- **Compare against the original, in both editors.** A toolbar button (and
  the V key) shows the untouched capture while held down, or locks that view
  on with a tap until tapped again; a small badge marks it either way so it
  is never mistaken for the edit. In the video editor this only hides
  overlays, since fades and the export resolution were never shown in the
  live preview to begin with, and the current cuts stay in effect.
- **Video length, resolution and file size in the library and copy history.**
  A duration badge sits on a video's thumbnail, and its resolution and file
  size show in the tooltip; an attachment from before this feature picks
  these up in the background the first time it is shown. The main grid is
  unchanged.
- **Search can look inside an attached picture** (expert menu, off by
  default). Recognized text is never shown anywhere, never exported and
  never synchronized; it exists only to be searched, ranks below a match on
  the name or the prompt body, and a hit found only there carries a "found
  in image" badge. Turning the setting on adds an action that reads every
  existing picture once, in the background, with progress and a cancel
  button.
- **Keep an old version as its own entry.** Next to "Restore", the version
  history gets a second button that leaves the current entry untouched and
  adds the chosen version as a new entry instead, named after the version's
  date and selected right away.
- **Compare two entries side by side.** Pick two entries in the library, or
  choose "Compare with" on a tile, to see both next to each other with the
  differences highlighted, and take either side's text over into the other.
  The duplicate finder uses the same highlighting for its pairs.
- **A notice after an update.** Once a new version has started, a small message
  links to what changed; the full history stays reachable from the About box at
  any time.
- **Better contrast in every theme.** Field borders, small accent colored
  labels, the video editor's tabs and tinted tile text now clear the contrast
  requirement everywhere, and an automated check keeps it that way.
- **Floating buttons remember their screen.** A pill or folder whose saved
  screen is gone opens on the main screen, marked as parked, and returns on its
  own once that screen is back. An expert action brings every floating window
  back at once, and an optional cleanup can hide a long parked view, never
  delete it.
- **Undo right in the message.** Deleting a view, clearing the copy history or
  the clipboard inbox, deleting a tag, and batch deletes or tag changes now
  offer an undo button on the message that confirms them. With the undo time
  set to Off, deleting a view or merging tags asks first instead.
- **An archive.** Set a prompt aside without deleting it: archived prompts
  leave the library and the grid, stay findable by search, and travel with
  exports and backups. A toggle above the library brings them back into view.
- **Saved searches.** Keep a query with its tag filters and sort order as a
  chip above the search field and bring the whole search back with one click.
  Rename, delete or reorder them as you like.
- **The library as tiles.** A toggle next to the type filter switches the
  library to large preview tiles with the name below; clicking, double click,
  the context menu and multi-select behave exactly as in the list.
- **Export the usage statistics.** A button next to the statistics themselves
  saves them as CSV, TXT or JSON: per-entry copy counts and last-used dates,
  plus the daily activity chart. Only there while statistics are being
  recorded.
- **A storage section in the statistics/backups window.** Shows how much disk
  space the database, attachments, screenshots, recordings, discarded
  recordings, backups, temporary files, edit states and the error log each
  use, with a total at the top and a button to open a listed folder. Measured
  once and cached; a button re-measures. Independent of the usage-statistics
  switch, since storage use and usage tracking are two different things.
- **Most-used tools in the statistics.** A new rubric next to the entry
  statistics counts how often each tool gets used: screenshots, the
  screenshot editor, text recognition, screen recording, the video editor and
  its export, dictation, the color picker, chaining, rotation,
  creating a grid folder, the duplicate finder and making a backup. A short
  list beside it names the tools nobody has touched yet. Counted only while
  usage statistics are on, stays on this computer, and is included in the
  statistics export.
- **Text preview for attachments.** A plain text, Markdown, JSON or CSV file
  attached to a prompt now previews its start right in the editor, below the
  file row, always as plain text and never rendered as markup. How many
  kilobytes it reads is adjustable in the expert menu, where the feature can
  also be switched off.
- **Copy formatted.** A second copy entry, in a tile's right-click menu and in
  the editor, offered only for a prompt whose text actually contains Markdown
  syntax. It puts the rendered version on the clipboard alongside the plain
  Markdown text, so Word, Outlook or a browser shows the formatting while a
  plain text field still gets exactly the Markdown source a normal copy
  would have given it.
- **An overview of everything that is kept.** The statistics and backups window
  gains one row per kind of kept data: the trash, the copy history, the
  clipboard inbox, recordings, discarded recordings, temporary exports and edit
  states. Each row shows how much it holds and how long it is kept, jumps
  straight to the setting that governs it, and can clean it up on the spot.
  Kept recordings gained a retention window of their own, off by default.
- **The video editor's limit on extra video sources is adjustable.** It used to
  be a fixed eight; it is now a number in the expert menu, from one to
  thirty-two, and still eight unless changed.
- **Search from the tray menu.** The tray quick copy menu gained a filter row
  that narrows its entries while you type, so a prompt can be found without
  opening the window at all.
- **A hint when a very similar prompt already exists.** Saving a new prompt
  that closely matches one you already have shows a quiet note about it
  instead of silently creating a near duplicate. It uses the same similarity
  value as the duplicate finder and can be switched off.
- **The editor keeps a draft.** Open text is saved every few seconds, and if
  the window or the app goes away before you save, the next start offers the
  draft back once. How often it saves is adjustable.
- **Fixed values for recurring placeholders.** Keep a list of names and values
  you use over and over; the fill-in dialog suggests them and never inserts one
  on its own. The list travels with the settings export.
- **Recent messages.** An error that shows as a toast and then vanishes is now
  also kept in a short list, reachable from the expert menu's data group: time,
  what happened and where, with the original text available for the ones the
  app translates. Copy the whole list or clear it from the same window. On by
  default, how many it keeps is adjustable, and switching it off keeps nothing.
- **Reordering view tabs.** A tab's right-click menu gets "move further left"
  and "move further right", grayed out at either end. Dragging works too: drop
  a tab in the middle of another to group them as before, drop it on the outer
  edge to move it there instead, with its own marker (a border for grouping, a
  bar between tabs for moving) so the two are never confused. A tab inside an
  open group moves within that group the same way. How wide that outer edge
  is, is adjustable in the expert menu.
- **Import from a folder.** Turns a folder of .md/.txt files into tiles, one
  per file, read only, nothing is ever moved or deleted. The file name becomes
  the name, a short first line becomes the note, each subfolder becomes a tag,
  and a file already using the rotation separator becomes a prompt with rotation texts. A
  preview lists every file with its tags, size and a checkbox, and grays out
  anything unreadable with the reason why. How deep it looks into subfolders
  and how many files it stops at are both adjustable in the expert menu.
- **Export recordings in a batch.** The recording folder's cleanup dialog gets
  a checkbox per file plus Select all/none; Export selected opens a small
  dialog for format, quality and a destination folder, then encodes every
  checked recording in one go and reports how many finished and how many
  failed. How many export at once is adjustable in the expert menu.
- **Quick profiles for the expert menu.** Three one-click profiles sit above
  the tabs: Quiet turns off everything that sounds, flashes or pops up a
  notice; Standard puts every setting back to its shipped default; All on
  switches on every feature, without touching anything destructive or
  anything that sends data out or costs money. A dialog shows how many
  settings would change and names the ten most important before anything
  happens. A profile writes once and is never remembered as a mode.
- **Backup content viewer.** Each snapshot's row can now open its own content:
  entry, view and tag counts, the most recent change inside it, the program
  version that made it, and whether its rows are sealed the normal way or
  fell back to plain storage. Below that sits every prompt the snapshot
  holds, with its own edit date, size and kind, searchable by name and
  sortable by any column, with a button to restore that single prompt
  straight from the list.
- **Chain overview strip.** While chaining, a strip above the grid lists the
  picked steps in order, with small marks for the placeholders each step
  needs and the reserved names it fills by itself; a step turns red when
  nothing earlier in the chain answers a placeholder it needs. Drag a row to
  reorder the chain right there. Switchable off on its own in the expert
  menu.
- **Third-party licenses in the About window.** A new section lists every
  open-source component that ships in the app (one row per name, with every
  version in use), generated at build time from the real dependency list so it
  can never fall out of date; the FFmpeg license text ships beside the
  installer, with links to its source. Each
  entry expands to its full license text, searchable once the list passes
  twenty entries. The same generated list replaces the hand-maintained
  content of THIRD-PARTY-NOTICES.md.
- **Data folder lock.** Pointing the data folder at a synced folder (OneDrive,
  Dropbox, Google Drive, iCloud Drive, Nextcloud) now shows a one-time warning
  about the risk of two computers writing to the same database at once. A
  small lock file next to the database tracks which computer is using it: a
  second computer that finds another machine's fresh lock opens everything
  read-only instead and says so with a permanent banner, while a lock nobody
  has refreshed for a while is taken over automatically instead of leaving
  anyone locked out. Switchable off in the expert menu, on by default.
- **Key overlay for recordings** (expert menu, off by default). Records
  which keys are pressed anywhere on the screen while a recording runs, as
  key identifiers and timestamps only, never any text. By default every key
  is shown, including typed text, and a focused password field is skipped
  for as long as it stays focused and shows up as a gap instead, though this
  is not guaranteed since it relies on Windows reporting the field
  correctly. A "Shortcuts only" switch restricts capture to combinations
  with Ctrl, Alt or Win plus Enter, Tab, Esc, arrows and F keys, for a
  recording with confidential input. The video editor's new "Keys" overlay
  turns this into a picture: four keyboard-layout presets (keys pressed,
  half keyboard, full keyboard, game keys) plus a free selection, sharing
  the same range, duplicate, snap and export as every other overlay. How
  long a released key stays visible is adjustable in the expert menu.
- **Camera recording** (expert menu, off by default). A "Record camera"
  entry on the record button's right-click menu opens its own small window
  with a live preview and its own Start/Pause/Stop, audio source, resolution
  and target folder. The window itself, or its status dot in the recording
  bar, is always visible while the camera runs: no silent camera. It
  records to its own file, never burned into a screen recording, so either
  can be repositioned later. Running alongside a screen recording, both
  share the same start point, and the video editor opens the screen
  recording with the camera laid on top as an aligned overlay once both are
  finished; with no screen recording running, the camera take is its own
  zero point and opens on its own. Default camera, resolution and frame
  rate are all adjustable in the expert menu.
- **JSON export and import for prompts**, alongside CSV and TXT: one Export
  button plus a format dropdown replaces the three separate buttons. JSON is
  the only one of the three that can carry a prompt's full rotation
  texts, tags, notes, a hotkey and a color without joining them into a
  single field. Import decides CSV or JSON from the file's own content, never
  its extension. Images stay out of all three, same as before.
- **The recording control bar can be dragged to move it**, including onto
  another monitor; the moment you drag it, it stops following the recorded
  window for the rest of that recording, and follows again on the next one.
  Its two audio buttons also mute system sound or the microphone instantly
  while recording, without dropping the track: a muted source keeps
  recording silence and can be unmuted again in the same recording.
- **The recording folder's row in the expert menu now shows how many videos
  are in it and how much space they use**, with a "Clean up..." button that
  lists files older than 7, 30 or 90 days and the space it would free, for
  confirmation before anything is deleted.
- **The video editor's export destination is now an editable field**: type a
  path directly, use "Save as..." for a full save dialog, or "Export to..."
  to keep the file name and change only the folder; switching the format
  only rewrites the extension. "Export and copy" skips naming a destination
  entirely, exporting into a self-cleaning temporary copy (removed after an
  hour, and again on the next launch, both adjustable) and putting the
  finished file straight on the clipboard.
- **The video editor's export destination now has its own file name field**,
  separate from the folder path, with the extension shown beside it. A name
  with a path separator or a reserved Windows character is rejected on the
  spot, with Export disabled until it is fixed. An existing file is never
  replaced: the export takes the next free name.
- **A time range filter in the copy history.** A new field next to the source narrows
  the recently copied list to today, the last 7 days or the last 30 days.

### Improved

- **The fill-in window fits its form.** The window that asks for placeholder
  values when you copy from outside the app is now fully opaque, only as wide
  as its fields need, shows the focus frame of a field in full, and grows while
  a choice list is open so its options never hide below the form.
- **A placed text box opens again.** Double-click a text box in the screenshot
  editor (with any tool) or press F2 on the one you just placed to correct it.
  Size and color can change while it is open, and one undo brings back the old
  text.
- **Window buttons in the screenshot editor.** The editor bar now has minimize and
  maximize/restore buttons next to the close button. Drag the bar or its title to move
  the window, double-click it to maximize or restore.
- **Video editor bar.** The whole bar now drags the window (the file name and title
  too, not only the empty strip), as does the camera window bar. The editor also
  has minimize and maximize/restore buttons next to the close button.
- **Video editor selection.** Dragging on the timeline now selects a range straight
  away (a plain click only moves the playhead, the ruler strip scrubs). Trim, cut and
  "use selection" stay disabled with a hint until a range exists. Trim clears the
  selection, a cut sticking out of the trimmed part is clamped to it, cuts that touch
  merge into one cut (one undo step), the mark-out button comes before mark-in, and
  the trim fields can no longer cross each other.
- **Keys overlay preview.** The preview now shows the W key as pressed (not Esc or the
  first key), with a short hint under the settings that explains the highlighted key.
- **Remove overlays from the list.** Every overlay row has a cross at its end: the first
  click turns it into "Remove?", the second removes the overlay (Ctrl+Z brings it back).
  Delete or Backspace removes the overlay selected on the picture.
- **Expert menu cards sit without gaps.** The cards of a tab now fill columns
  from top to bottom, so a short card is followed by the next card instead of
  empty space. The reading order is therefore column by column, not row by row.
- **One list of recent searches.** The library, the copy history and the
  global search now share one list of recent searches with one look, so a
  term you searched in one place is offered in the others. The separate lists
  of earlier versions are merged into it once.
- **The video editor never scrolls at its smallest size.** Its minimum window
  size is now 920 × 600, where preview, timeline and side panel all fit side by
  side.
- **Help tabs stay on one line.** In a narrow window the help tabs scroll
  sideways with a soft edge, like the expert menu's, instead of wrapping.
- **The record button follows every way of starting, pausing and stopping.**
  A hotkey, the tray menu or the control bar now updates it at once, instead
  of within a few seconds.
- **The screenshot editor replaces the dialog that followed it.** What the old
  result dialog offered now sits in the editor's bottom bar: Copy, Save (into the
  screenshot folder), Save as with a format choice, Save as button, Recognize
  text and New screenshot, then Close on the right. Close, the X in the corner,
  Esc and Enter all keep the edited result, so there is no separate Cancel and
  no second window after a capture. The expert switch that turned the editor
  off is gone; its settings now depend on the screenshot feature.
- **The screenshot editor's text box is narrow and black on white.** The box
  now wraps the letters you type instead of stretching across the picture, shows
  black text on white, and the text lands exactly where you typed it. Text
  starts black on a white backing (new choice "White" next to none, plate and
  outline) and remembers its own color apart from the other tools.
- **The screenshot editor's options stay put when you change a size.** Picking
  a stroke width or typing a number no longer rebuilds the options panel, so it
  does not jump and the keyboard focus stays in the field. Saving the last size
  no longer wakes the floating button windows either.
- **Screenshots stay sharp on scaled displays.** At 125 or 150 percent
  Windows scaling the editor's 100 percent view now shows one picture pixel per
  screen pixel instead of a stretched copy, and magnified pixels stay crisp. The
  frozen picture behind the capture overlay keeps full color detail, so
  colored text no longer smears.
- **Cropping a screenshot works by dragging the frame.** The crop tool starts
  with a frame around the whole picture; pull its edges or corners in to crop,
  and the view zooms to the result. Each drag is an undo step, and dragging
  the frame back out to the picture edge removes the crop again.
- **Screenshot editor tool options open under the tool button.** Width, color,
  fill and the other fields of a tool no longer crowd the toolbar, which stays
  a single row; picking a tool, or clicking the active one again, opens its
  panel, and a press on the picture, an outside click or Escape closes it.
- **The screenshot editor toolbar fits the narrowest window.** Below 760 pixels
  Fit and Resize show as icons, so the whole toolbar stays on one row in every
  language.
- **The screenshot editor's help button sits beside the close button.** It
  used to float in the middle of the title bar.
- **The expert menu groups are cards.** Each group sits on its own panel, two
  fit side by side at the default window width, and a row lights up under the
  pointer so the label and its control read together.
- **Folder tiles show a bigger preview.** The preview of a folder on the grid
  now fills the tile above its name and shows up to six members (four on a
  narrow tile), with one or two members shown large.
- **Demo mode speaks your language.** The sample entries, tags, tabs, folder
  and attached files are now shown in the language the app is set to, in all
  eleven interface languages. Starting demo mode again after a language
  switch uses the new language.

- Text on tiles, folders, view tabs, messages and floating buttons only turns
  black on genuinely light colors now; a medium color that used to flip to black
  text keeps white text instead. Both the automatic choice and the brightness
  cutoff are expert-menu settings.
- The chain-start button on a tile no longer draws its own box; it keeps its
  size and picks up a drop shadow instead, so it stays out of the way on a
  plain tile and still reads clearly over a photo or screenshot tile.
- The chain overview's steps now flow left to right and wrap instead of
  stacking one per line, so a long chain takes far less vertical space; dragging
  a step to reorder it still works across a wrapped line.
- The offer to adopt an installed copy's data into a portable run now names its
  size and prompt count before you decide, remembers your answer for that exact
  location so it does not ask again every launch (a "do not ask again" box lets
  you decline the memory instead), and shows where your prompts ended up, with a
  button to open that folder, once you accept.
- A long library list opens noticeably quicker. Each row draws three small icons,
  and their markup was rebuilt from scratch for every single row; it is now prepared
  once and copied per row. With 500 prompts the list is built in 45 ms instead of
  71 ms, and the rows look exactly the same.
- Resizing a floating folder by its edge is smoother. The folder was completely
  redrawn (every member preview included) for each report the mouse sent, which
  is several times per screen refresh. It now redraws at most once per frame while
  you drag, and once more when you let go, so the size you release is always the
  size you keep.
- A library full of images redraws far faster. The window no longer receives every
  stored picture each time the grid is rebuilt; it is told which prompts have one
  and asks for the ones it is about to show, keeping the last 80 in memory. With
  500 prompts, 60 of them carrying a screenshot, one redraw moved 24 MB before and
  moves 0.3 MB now, and takes 26 ms instead of 67 ms. A picture that is still on
  its way leaves the tile on its normal name-and-color face and swaps itself in
  when it arrives, so nothing flickers.
- Saving is far quicker in a large library. Renaming one prompt, dragging one tile
  or changing one tag used to rewrite and re-encrypt every stored prompt; now only
  the prompts that actually changed are written, and moving prompts around updates
  nothing but their position. With 500 prompts, 60 of them carrying a screenshot,
  a single rename takes 36 ms instead of 1900 ms.
- Copying no longer writes to the disk on every single copy. Which text a prompt with
  rotation serves next, how often a prompt has been used and the date of its last use
  were saved the instant any of them changed: with rotate on paste switched on, that
  meant a full save on every Ctrl+V. They are now collected and written once the
  copying has been quiet for a second: 100 pastes in quick succession cost 100 disk
  writes before and one or two now. Closing the app, logging off Windows, a backup,
  an export, an import, a reset and moving the data folder all write immediately, so
  nothing is left behind; only an outright kill of the program (task manager, a power
  cut) can cost the last second of counters, never a prompt, never any text, and
  never a setting you just changed.
- Saving a prompt can no longer clear its image by accident: the editor only sends
  a picture along when you actually changed it, and the only thing that removes one
  is the remove button.
- The color picker's magnifier now starts at 4× instead of 8×, so you see more of
  the area around the pixel you are aiming at; the wheel still changes it and the
  value you stop on is remembered.
- The global-hotkey field in the settings is wider, so a long combination is no
  longer clipped by the two buttons beside it.
- The help window's scrollbar sits at the window edge instead of floating inside
  it, and the backup password warning fits on one line instead of three.
- Deleting several prompts at once confirms on the button itself: the first press
  turns it red and names the count, the second deletes and reports what moved to
  the trash. No dialog jumps under the pointer any more.
- The help page is split into chapters with a row of jump buttons, instead of one
  long list of twenty-five topics.
- The color-pick confirmation keeps its three formats on one line and marks the
  one already on the clipboard, instead of repeating it in the message and
  wrapping the rest onto a second row.
- The expert menu's "only changed" filter is a button beside the search field
  rather than a full row of its own.
- Usage statistics fold away as one block in the backup window, its own switch
  included.
- A folder no longer stamps a number on its preview; the member count is in the
  tooltip, where the rest of its description already was.
- Tag chips, the update button's width and the prompt count beside the library
  title were all tidied up.
- Backup retention is now a quick pick: Light (5), Normal (10), Heavy (20) or
  Advanced, instead of a switch plus a number field. Advanced still opens the
  same day/week/month/year settings as before.
- The editor's tags, hotkey and version history now share one collapsible
  "Advanced options" section instead of three separate controls.
- The grid can now be filtered by tag too, from a new button in the header;
  tiles that do not match dim instead of disappearing, so the layout never
  shifts underneath you.
- The backup list now shows what is actually in each snapshot: click the
  prompt count to reveal the names.
- The library can now be sorted by "last edited", alongside the existing name/
  most-used/recently-used options.
- Import now shows a preview (what's new and what's already in your library)
  before anything is actually imported.
- Floating pills and folders now have a "Hide until restart" option in their
  right-click menu, alongside the existing permanent Remove/Dissolve.
- A PDF attachment can now show a page other than the first: a page number
  field appears next to it in the editor.
- The changelog in the update dialog is laid out instead of dumped: headings,
  bullets, tables and highlighted terms, in a box that takes the height of the
  release notes and scrolls only once they outgrow the window.
- Dragging one button, tab or tile onto another now shows what would happen: the
  target dims behind a folder mark in the accent color, the same gesture in all
  three places and readable on any tile color and in every theme.
- Tags are findable and look like the rest of the app: the editor's tag field has a
  handle that opens the list of tags you already have (as a proper dropdown, with
  a line inside it when there is nothing to offer instead of an error message) and
  the library's tag filter is a labelled row of chips built like the type filter
  above it, with clearing and managing set apart as actions.
- The copy history reads like the library: same rows, same tags, a type chip
  where it is not plain text, and the timestamp as a quiet second line.
- Dropdowns, color popovers and context menus flip above their anchor when there
  is no room below, and never open past the edge of the window.
- The favorites section of the tray menu is on out of the box.
- The privacy switch that keeps the window out of screenshots is now phrased from
  your side and named **Allow screenshots of Prompt Saver**. It ships off, so the
  window still stays out of screen captures by default, but anyone whose screenshots
  come out empty now finds the reason under privacy in the expert menu. An
  installation that had the old hiding turned off keeps its screenshots.
- The editor's font and size dropdowns moved up to sit right under the name row,
  with the other row-level settings, instead of down by the character/token count.
- The quick grid-size control in the header can now be set to appear only while
  you point at the header, for a tidier toolbar (expert menu, off by default).
- A floating button or folder left completely off-screen (say, after unplugging
  a second monitor) is dropped automatically on the next launch; one merely
  hanging over an edge is left alone.
- Dragging a tile to a new spot now shows a brief "Tile moved" toast with an
  Undo button, so a mis-drop can be reversed with one click instead of
  dragging it back by hand.
- The theme editor has a **Revert changes** button that undoes everything
  done since it was opened without closing it; Cancel still discards
  everything and closes the editor.
- Custom themes can be **exported to a file and imported back**: handy for
  sharing a theme or carrying it to another install. An imported theme is
  validated the same way a hand-typed one would be.
- Version history now highlights **what actually changed** between two
  versions (words added or removed) instead of just showing the raw old
  text for you to compare by eye.
- A backup is now either whole or absent: the snapshot is written under a
  temporary name and only then renamed, and a failed one leaves nothing behind.
- "Duplicate" on a prompt's context menu now opens the same dialog as creating a
  new one, prefilled with everything from the original, so you can change
  something before it exists, or cancel and leave nothing behind, instead of a
  silent copy landing in the grid.
- The placeholder fill-in dialog gets a "Clear all" button, so starting over on a
  prompt with several placeholders is one click instead of one per field.
- Saving a prompt with an empty `{#{ }#}` placeholder now warns first: it would
  otherwise sit in the copied text exactly like that, since it never becomes an
  actual placeholder.
- The backups window can open its snapshot folder in Explorer directly.
- A long export, recording conversion, ffmpeg download, backup or import now
  fills the Windows taskbar icon with its progress, so it stays visible while
  the app sits in the background. Its progress bar also shows a plain "about X
  left" once enough has run for the guess to be worth showing. Both switchable
  off in the expert menu.
- A video export or recording conversion that fails now names the actual
  reason in plain language (file incomplete, no space left, no access, and
  so on) instead of a raw ffmpeg log line. The exact log line stays
  reachable underneath in a closed "Technical details" row with a copy
  button; a cancel was never treated as a failure to begin with.
- Closing to the tray for the very first time now explains what just happened
  (right-click the tray icon to copy a prompt without reopening the window)
  before the window disappears. Every later close is instant again.
- The editor's automatic-placeholder chips call out `clipboard`: it is the only
  one that reads live data instead of a fixed value, so it now stands apart from
  the rest.
- A feature that ships off now gets a small dot next to its switch instead of a
  "(Default off)" suffix crowding the label text.
- Every visual transition now follows the animation-speed expert setting,
  including the keyboard-focus ring's fade-out and the privacy blur effects,
  which previously always ran at a fixed speed.
- A view tab's right-click menu gets a **Duplicate** entry: a new, empty view
  with the same name, color and grid size, ready to build a variant of it from
  scratch.
- The backup password field now says plainly, right where you set it, that a
  forgotten password can never be recovered; previously that only showed up
  in a toast after saving.
- The theme editor's per-color reset button is a crisp icon now instead of a
  small, pixelated "×" character.
- The expert menu's search box now also matches a word that only appears in a
  setting's tooltip, not its label; three settings (hide scrollbars, grid
  lines, paused toolbar icons) get their tooltip shown at all again in the
  process; it had quietly stopped reaching them.
- Restoring a backup now takes the same safety backup first that resetting or
  deleting everything already did, if that expert option is on.
- Creating a prompt by hand now gets the same near-duplicate warning that
  importing already gave.
- The placeholder fill-in dialog now says when a field's value is the one from
  last time, for both a free-text field and a choice placeholder (which had no
  checkbox to hint at it at all).
- Every copy-history row gets an edit icon, same as the library, so you can
  open a prompt from its history without going to find it in the grid or
  library first.
- The editor now offers your 3 most-used tags right below the tag field:
  one click to add instead of typing them out every time.
- The tag manager gets a **Colorize** button: one click gives every tag
  without a color one from the palette, round-robin. Tags you've already
  colored yourself are left alone.
- The library preview's line count (2, until now fixed) is an expert value,
  adjustable from 1 to 4.
- A grid click swallowed by the copy cooldown now shakes the tile briefly
  instead of doing nothing at all; the cooldown itself was already
  adjustable (down to 0 to turn it off) in the expert menu.
- The "Backup created" toast now shows for automatic backups too, not just
  the manual button.
- New expert option: a colored border around the grid itself, in the active
  view's color (off by default).
- The library search now supports `-word` to exclude prompts containing it,
  combinable with a normal search term.
- The private-note field in the editor now has a quieter fill than the
  prompt text box, so the two don't read as the same kind of field.
- **Saving is noticeably lighter.** Every write used to re-check the whole
  database layout first; that now happens once when the app starts. A copy
  went through it twice per click and no longer does.
- **Text recognition no longer decodes the same image three times** on its way
  through resizing: one pass now, which shows on large screenshots.
- **Taking a screenshot no longer blocks** while the image is compressed and
  written; the work moved off the thread that keeps the app responsive.
- Typing in the expert menu's search box no longer rebuilds all five tabs on
  every keystroke, and the quick launcher prepares its search index once
  instead of on every keypress.
- **The background chores share one timer instead of one each.** The automatic
  backup, the update check, the language-pack watch and the temp-file cleanup
  used to keep a thread apiece, each asleep almost all the time; they now take
  turns on a single one, which also means closing the app no longer has to wait
  on a chore that was parked for the next few hours. The temp-file cleanup runs
  every few hours now instead of only at startup, so an instance left running
  for days keeps tidying up after itself.
- **Keyboard navigation reaches every dialog and popover now**: Tab no
  longer leaks past whichever one is open into the dimmed page behind it, and
  closing the prompt editor, a confirmation dialog or the settings panel
  returns keyboard focus to whatever you had focused before you opened it.
- Six previously mouse-only row icons (favorite, edit, delete and
  add-to-layout, in both the library and the copy history) are now reachable
  and operable by keyboard.
- Eight error messages (failed save, import, export, dictation, update
  download or turning on the color picker) now say what you can do about it,
  not just that it failed.
- A handful of low-contrast colors (muted text in three themes, the dark
  theme's red) were nudged to meet accessibility contrast guidelines; nothing
  else about those themes changed.
- Opening the statistics dialog and switching prompt syncing on no longer make
  the rest of the app wait: both now do their reading and writing without
  holding everything else up.
- Importing a file, a theme or a synced Markdown file reads it under a size
  limit in one pass, so an unexpectedly huge file is refused instead of being
  pulled into memory whole.
- **An expert-menu category's reset button now also clears a setting hidden
  behind a switched-off toggle within that category**, instead of leaving it
  stuck at its changed value where it could never be reached again without
  first turning the toggle back on.
- Pill folders, grid folders and view-tab groups now read as the same idea
  everywhere: one wording and one folder icon for all three, instead of each
  kind describing itself a little differently.
- The chain button's tooltip now says what chain mode does, and the rotation
  switch has a tooltip of its own, so the two are easier to tell apart at a
  glance instead of only in the help.
- The dark shadow behind white text on a colored tile, folder or floating
  button can now be switched off or dialed to a different strength in the
  expert menu, next to the black/white text switch.
- **Saving a prompt with a large attachment no longer freezes the other
  windows.** Copying the file, reading its properties and recognizing text in
  a new picture now happen before the library is locked, so copying and
  searching keep working while a big save runs.
- **Camera recording no longer stalls the window every second.** Saving each
  recorded chunk moved off the main thread, and the chunks are still written
  strictly in order.
- **The Markdown folder check no longer copies the whole library every few
  seconds.** The poll first looks at file sizes and dates only and copies the
  prompts and settings just when a file actually changed.
- **Saving with Markdown folder sync on no longer rereads every file.** The
  app remembers what it last wrote to each file and skips the ones that are
  still exactly that; an edit made outside the app is still noticed.
- **Opening the trash no longer loads every trashed picture.** The list asks
  only for names, a short text preview and dates, and runs off the main
  thread, so a large trash opens at once.
- **The batch export dialog reads the lengths of the selected recordings in
  parallel.** Choosing many recordings opens the dialog faster and no longer
  ties up a background worker one file at a time.
- **Searching the library with picture text search on draws the list once per
  keystroke pause instead of twice.**
- **Finding duplicates copies far less data while the library is locked.**
  Only names, texts, variants and tags are copied for the scan, not the stored
  pictures.
- **Favorite tiles show a small star in their top-right corner.** It can be
  switched off in the expert menu under Favorites.
- **Tile folders show how many tiles they hold and one color dot per tile**
  instead of tiny unreadable previews.
- **An open tile folder dims the grid behind it and has a title row with
  rename and close buttons.** It sizes itself so every tile fits.
- **The tile menu groups hiding and view placement under one "Views..."
  entry.** It can also move a tile to another view.
- **The input field at the bottom is short, "New prompt...".** The save
  shortcut moved into its tooltip, so the field stays on one line in a small
  window.
- **The tile folder has a clearly visible frame in the light themes.** The
  dark themes get a slightly clearer frame too.
- **The private note has a label.** The note field in the editor now says
  "Note (only for you, never copied)" above it instead of only a placeholder.
- **The editor opens with the caret where you want to type.** A saved prompt
  without Markdown opens in its text with the caret at the end; other prompts
  keep the caret at the end of the name instead of selecting it.
- **The editor footer is Delete, Cancel, Save.** Delete is red text without a
  frame on the left; Cancel closes the editor and asks first when something was
  changed, like the X.
- **The tile picture is chosen from a well before the name.** The editor's
  media button is now a dashed slot to the left of the name field, named
  "Choose a tile picture".
- **The prompt field in the editor grows with its text.** It starts at its usual
  size, grows as you type up to the height of the dialog, and scrolls inside
  itself beyond that; with the history open it keeps its smaller cap.
- **The placeholder section appears only when the text has a placeholder.** Until
  then a link under the text, "Insert placeholder", reveals it; once shown it
  stays until the editor closes.
- **The rotation switch is under Advanced options in the editor.** While rotation
  is on, the collapsed head shows a "Rotation" badge; the entry list still
  replaces the text field in place.
- **A shorter color row in the editor.** The rainbow swatch for a free color moved
  behind the "More colors" button; a prompt that already has a custom color
  keeps it in the short row.
- **Screenshot editor: the finish button is now called Done.** It says what
  it does, and Copy confirms with a short notice.
- **Screenshot editor: opens with the tool you used last.** The very first
  time it still starts with the hand.
- **Screenshot editor: undo and zoom moved to the bottom bar.** The toolbar
  stays one line and the picture gets more room.
- **The main window comes to the front when a recording ends** and shows the
  result, whose bottom row has a **Video editor** button.
- **The video editor's Export is its own tab.** It has Back and Stop export
  buttons, and Escape on it returns to the Edit tab first. Escape closes one
  layer at a time instead of everything at once.
- **Overlays can be selected by clicking the preview.** A click on an overlay
  in the picture selects it, as clicking its timeline row does.
- **The video editor works with keyboard and screen reader.** Controls, the
  timeline, the marks and the mute buttons have names and can be reached and
  operated by keys, including Shift+Home and Shift+End.

### Fixed

- **Long video edits export again.** An edit with many key presses or
  keyframes no longer fails on Windows' command length limit, a file name with
  an apostrophe no longer breaks the export, long exports that still make
  progress are no longer stopped after 30 minutes, and a batch export never
  overwrites a file.
- **Recordings and the microphone.** Two recordings started within the same
  second no longer overwrite each other, a lost microphone track is reported,
  and closing the window to the tray while dictation is starting no longer
  leaves the microphone open.
- **Windows and buttons remember where they belong.** A floating button whose
  screen was unplugged returns to that screen, and a maximized main window
  keeps its normal size for the next start.
- **No freeze when quitting during a backup or import**, and several settings
  that wrote to disk on the interface thread no longer stall every window.
- **Deleting all data asks again when the safety backup fails** instead of
  deleting without one.
- **Closing the editor while it saves** no longer loses the new prompt from
  the grid.
- **Copy history after Undo** shows the newest copies first again, and the
  history limit counts correctly after single entries were deleted.
- **Finding duplicates is much faster** in large libraries.
- **Screen readers** now hear the quick launcher, the tray menu, folder
  members and dialog titles, and every window reports its language.
- **Many smaller fixes** in the video editor, screenshot editor, camera,
  recording bar, settings and expert menu.
- **Moving the data folder takes everything along.** Attachments and
  recordings move with the library and their links point to the new place.
  Afterwards the app offers to delete what it stored in the old folder and says
  what that is. A move waits until a running recording has stopped, and the
  window stays usable while a large library is copied.
- **A maximized main window opens maximized again** after a restart and still
  knows its normal size.
- **A still frame taken at the very end of a clip** no longer fails.
- **Video export and the library under fast clicks.** A double click on Export
  in the video editor starts one export, not two, and deleting many library
  entries at once no longer freezes the window or loses a selection made while
  it runs.
- **Dates and units in your language.** The statistics text export uses the
  interface language and real dates instead of second counts, durations in the
  expert menu and the backups window use the language's own unit names, and the
  last folder sync shows the date when it was not today.
- **The version history row wraps** instead of cutting off its buttons in
  longer languages.
- **A failed save no longer leaves half a change behind.** Adding, deleting,
  restoring and resetting now either land completely or report the error and
  keep the previous state, a counter write that failed is retried, backups are
  never overwritten in place, and picture text left behind after the text index
  was switched off is removed at the next start.
- **Region recordings at a screen edge.** A selection that reaches past the
  monitor records the part on screen instead of a black video, pausing no longer
  shifts the timeline, a cancelled Windows shutdown keeps the recording running,
  and switching the key overlay off stops recording keys at once.
- **Search finds more.** The global search finds words that appear only in a
  picture or a help tip and lists a file name once, and the history search also
  looks at rotation texts, tags and notes.
- **Smaller fixes** for floating buttons that vanished after a quick undo, a
  second placeholder window that cancelled itself, the chain clipboard, the
  file dialog, the theme preview, video crops on odd sizes, batch export names,
  the storage view's backup size and the backup restore scope in the command
  line help.

- **ffmpeg unpacks much faster.** The download no longer slows itself down with
  thousands of progress updates, both tools unpack at the same time straight to
  disk, and the button says when the download is done and unpacking runs.
- **Recordings survive more endings.** The earlier parts of a "finish and
  continue" take are saved, moved or discarded together with the last part
  instead of being cleaned up an hour later. A take stays safe while its result
  dialog is open, quitting the app or signing out of Windows during a recording
  stops and saves it, and installing an update or restoring a backup waits until
  the recording is over.
- **The portable version updates itself correctly.** It opens the release page
  instead of installing a second copy next to itself.
- **Confidential prompts keep working after a vault change.** An entry from
  another vault shows as locked instead of empty and can no longer be
  overwritten by accident, moving the data folder locks the vault again, saving
  an edit after the vault timed out asks for the password, and confidential
  entries exported as encrypted JSON come back as confidential.
- **Japanese dictation keeps ordinary words.** Spoken punctuation no longer
  turns words such as 始まる or かっこいい into punctuation marks; period and
  comma are now 句点 and 読点.
- **Many smaller fixes** in the recording bar, video editor, screenshot editor,
  library, placeholders, hotkeys, floating video buttons and the clipboard inbox,
  plus better contrast for the favorite star, color swatches and warnings.

- **Auto rotation works with placeholders.** A rotating prompt with Auto on and
  placeholders in its texts now asks for all of them once and advances on every
  paste, instead of falling back to one copy at a time.
- **Low disk space during a recording is noticed again.** The warning and the
  automatic stop while recording never fired, because the free space check
  failed on the recording file itself.
- **A cancelled recording can be restored.** Cancel moves the take to the
  recently discarded recordings instead of deleting it at once.
- **Fewer things lost by one key press.** Escape or the close button in the
  screenshot editor asks before throwing edits away, the camera's close button
  keeps a running take, and deleting a discarded recording or clearing the
  message log asks first.
- **Escape and Tab follow the dialog on top.** Nine dialogs and popups (search,
  import previews, batch export, the theme editor, text recognition and more)
  closed the window behind them on Escape or let Tab wander into the page.
- **A question over the screenshot editor is visible.** The "replace?" question
  for a new capture opened behind the editor; a second question no longer
  cancels one that is already open.
- **Layout fixes.** Tray menu rows have their full height, the microphone lane
  in the video editor is no longer cut in half, the folder list of a tile menu
  opens next to the menu row, and checkboxes follow the theme everywhere.
- **No more freezes during disk work.** Taking over an old data folder,
  cleaning the recordings folder, resetting the expert menu and opening a
  folder from a list no longer hold up every window.
- **A failed selective restore can no longer lose data.** Restoring only data or
  only settings from a backup now writes everything into the database file
  before the journal is removed.
- **Removing a view from the command line** dissolves its grid folders, so their
  prompts are not stuck in a folder nobody can reach.
- **Small fixes.** A recording hotkey that is switched off no longer counts as
  taken, a failed batch export item no longer stops the rest, and the counter
  placeholder only counts up when the copy really happens.

- **A deleted prompt stays deleted.** After a settings reset or a move of the
  data folder, a prompt deleted next could come back after a restart, and
  restoring it from the trash then blocked every later save.
- **Restoring the oldest backup no longer deletes it.** The safety backup taken
  before a restore could rotate away exactly the backup you picked, in the app
  and from the command line.
- **Picking a data folder that already holds data loads that data.** The running
  session used to write its own state over it.
- **Confidential entries keep their text.** Assigning a hotkey, switching
  rotation or taking a side in Compare could empty a confidential entry or
  encrypt it twice. Auto rotation no longer pastes encrypted text, and a
  confidential entry is locked again on time when the lock timeout runs out,
  also when you shorten the timeout.
- **The command line refuses confidential entries for copy**
  and can no longer export over the database or a backup.
- **Recording pauses no longer count against the maximum length**, and a
  recording no longer stops when you close the window it was switched away
  from.
- **The video editor keeps an end-only trim and the microphone track of an
  opened file**, and a trim made long ago is no longer dropped after many
  edits.
- **The screenshot editor takes typed numbers in its fields** and its
  shortcuts work again while a switch or slider has the focus.
- **Edit in the recording dialog closes the dialog**, so Save and Copy can no
  longer move the file away from the open editor.
- **New folder on a single tile asks for a second prompt** instead of failing,
  since a folder needs two.
- **Grid tiles no longer vanish or overlap** after hiding a tile in a view,
  shrinking the grid, editing folders or dragging a tile out of a folder.
- **A command line call waits for the running app** to finish a long import or
  backup instead of reporting a failure after five seconds.
- **A portable copy in a folder it cannot write to** keeps its data in AppData.
- **Names with a dollar sign show correctly in messages.**
- **Cancelling the ffmpeg download in the video editor is quiet.** The download
  button there now behaves like the one in the expert menu: a click while it runs
  cancels it, and a cancel no longer shows an error.
- **Recordings with a microphone open cleanly in the video editor.** The editor
  now merges the microphone track into the recording before it opens the file for
  playback, so Windows no longer refuses to replace the file while it is in use.
- **Discarded video edits stay discarded.** Closing the video editor with Discard
  still stored the dropped edits, and the next open offered them back. They are
  now forgotten.
- **Back up now no longer starts two backups on a double click.** The button
  stays grayed out until the backup is written.
- **The screenshot editor lets go of old image sizes.** Every resize kept the
  picture from before it for as long as the editor stayed open. Only the steps
  Undo can still reach are kept now, and closing the editor frees the whole
  session.
- **The camera clock stops while a take is paused.** The running time used to keep
  counting through a pause and showed more than the recording holds; it now
  freezes on pause and carries on from there.
- **The recording dialog locks its actions while it converts.** Save, Save as,
  Copy, Attach and Video editor are grayed out until the conversion is done, so
  none of them can act on a file that is about to be replaced.
- **A new screenshot no longer replaces unsaved editor work silently.** While
  the screenshot editor holds edits, a new capture asks whether to replace
  them or keep editing; the new shot is on the clipboard either way.
- **The search overlay can no longer get stuck open.** Opening it and closing
  it again within a moment (button or Ctrl+K twice) could leave it on screen
  where Escape and a click outside did nothing.
- **A button with a placeholder respects the copy cooldown.** Clicking it
  again right after a copy asked for the values a second time, on the grid and
  inside a folder; it is now held back like any other button.
- **Archived buttons no longer show up as "do not fit".** An archived prompt
  is hidden from the grid, but it still counted toward the "do not fit into
  this grid" notice and the grow step.
- **"Edit prompt" no longer overwrites unsaved typing.** Choosing Edit for a
  prompt from outside the window (tray or button) while the editor holds
  changes now asks before replacing them.
- **Floating buttons and folder members fill in placeholders.** Clicking a
  button or a folder member whose prompt has a placeholder used to copy the raw
  text; it now asks for the values like every other way of copying, and copies
  without pasting.
- **The first update check runs right after you answer yes.** Answering the
  first-launch update question with yes now checks at once instead of at the
  next start.
- **The data folder lock is never written in place.** Another running copy
  reads that file while it is refreshed; a refused swap now keeps the old lock
  and the next refresh tries again.
- **Safe overwrites follow links and give way where they cannot work.** Replacing
  an export through a shortcut-like link changes the file behind the link, and a
  folder or file that does not allow the swap is written in place as before.
- **Leftovers of an interrupted save are cleaned up.** A crash in the middle of
  writing a settings, library, backup or sync file could leave a temporary copy
  behind; copies older than an hour are now removed at start in the data folder
  and the markdown sync folder.
- **A setting can no longer be set to "not a number".** `settings set` on the
  command line refuses NaN and infinite values, which
  would have made the whole settings file unreadable on the next start, and a
  number set that way or in the app is held to the range the setting offers.
- **The clipboard inbox skips huge texts.** A copied text of more than 200,000
  characters is no longer stored in the inbox, so one accidental copy of a
  giant file cannot fill the database, and the size is checked before the text
  is read, so such a copy no longer takes a large amount of memory either.
- **Restoring an old uncompressed backup checks its size first.** A plain
  snapshot from before the compressed format now has the same 512 MB ceiling
  as a compressed one, so an oversized file is refused instead of being copied
  beside your data.
- **Numeric settings are held to their slider range when they load.** A
  hand-edited settings file or a settings import with an absurd number (a
  folder import limit of a quintillion, a negative port) is now brought back
  into the range the expert menu offers, and a value that is not a number is
  dropped in favour of its default. The retention dropdowns (trash, copy
  history, recordings) keep their presets and whole numbers from 1 to 3650; a
  fraction below one day now means keep, and the day arithmetic can no longer
  overflow into purging everything.
- **Two computers starting on one shared data folder can no longer both take
  ownership.** The folder lock is now claimed in one step and rewritten
  atomically, a lock is taken over only after it has stood still for the whole
  waiting time on this computer's own clock (not by the other computer's
  timestamp), and a computer that finds its lock taken goes read-only instead of
  writing over it.
- **Exports and backup files you overwrite are replaced safely.** Saving a prompt
  export, a backup file, a settings export or a statistics export now writes
  to a temporary file first and swaps it in, so a full disk or a crash in the
  middle can no longer destroy the file you were overwriting.
- **Double-clicking a bar button now folds both bars.** The shortcut for the
  three bar buttons never fired because the first click hides the button; a
  second click close to the first one now does it.
- **The tray icon menu opens at once and can no longer freeze the app.** The
  menu window is now prepared once in the background and reused, instead of being
  built anew on every right-click, and a backup or an index run that is busy with
  your data no longer blocks every window while the menu opens.
- **No white field on the main screen after start-up.** The hidden
  screenshot overlay that is prepared at launch is now created tiny, far
  outside every monitor and with a dark backdrop, and is put away again if
  anything shows it while no screenshot is running. It can no longer appear as
  an empty white rectangle until the main window is opened.
- **No empty window at start-up.** Floating buttons and button folders now
  appear only once their content has loaded, so a slow start of the web view
  after logging in no longer leaves a blank rectangle on screen.
- **Uninstalling an all-users install leaves no entry behind.** The app no
  longer stays listed under installed apps, and its Start menu shortcut is
  removed, after uninstalling an install made for all users.
- **Full expert reset keeps the vault and the backup password.** It used to
  wipe the vault's key data, which left every confidential entry unreadable
  for good, and the backup password.
- **Importing a backup that brings another vault locks the vault.** The old
  unlocked session no longer seals new confidential entries against a key that
  does not match the imported vault.
- **A command that was refused no longer changes the running app.** A delete,
  add or setting change sent through the command line while
  the data folder is read-only or locked is now turned away before it touches
  anything, and a write that fails is undone in memory too.
- **Markdown folder sync no longer loses or damages data.** A file with the id
  of a confidential entry can no longer overwrite it, a file whose prompt sits
  in the trash no longer comes back as a second prompt, and the cleanup of
  leftover files only removes files the app has known before, so a folder that
  already holds another machine's files, or a file you made or renamed by hand,
  is left alone. An edit the sync has noticed but not read yet is kept as a
  conflict copy instead of being overwritten. Notes with several lines and a
  text that ends with a new line now come back unchanged, and files saved with a
  byte order mark or as UTF-16 are read.
- **Markdown folder sync follows changes properly.** Open windows and the tray
  refresh when the sync imports something, a grid folder takes over the cell
  and color from the other machine instead of both machines rewriting its files
  forever, choosing the same folder under another spelling no longer deletes it,
  and a paused sync resumes as soon as you switch to a working folder.
- **Restoring or importing entries takes the matching vault key along.**
  Confidential entries of a backup open with the backup's own vault password,
  and a backup without a vault keeps yours. If confidential entries in the
  trash can no longer be opened because of that, the import says so.
- **An old snapshot no longer brings back old machine settings.**
  Restoring a local snapshot keeps this computer's update choices and
  clipboard watcher.
- **A leftover emergency copy can no longer overwrite what you just saved.**
  Once a save reaches the database, the old fallback file of an earlier failed
  save is removed.
- **Confidential entries stay readable after a settings reset or a settings
  import.** Resetting all settings, importing settings from a file or
  restoring only the settings of a backup now keep the vault key material of
  this computer, so the same password still opens the entries that were kept.
- **Importing a backup file is all or nothing.** The entries and the settings
  are written together, so a failed save can no longer leave one half
  imported while an error is shown. After a failed import the library and the
  settings are exactly as they were.
- **Importing settings from a file is saved before it applies.** If the save
  fails the import is undone and reported, and after a successful import the
  theme, tray, screenshot protection, pill windows and hotkeys follow the new
  settings at once.
- **Every dropdown now opens the same rounded, themed list.** The library sort,
  the export and save-as format pickers, the statistics export, the screenshot
  editor's text options, the video editor's export and overlay dropdowns and the
  camera window's microphone and resolution pickers used to open the square
  Windows list. They share one popup now, also usable from the keyboard (Enter,
  Space or Alt+Down opens it, arrows move, Escape closes it), and their closed
  look (corner radius, arrow spacing, border) matches everywhere.
- **The video export panel no longer has two "Save as" buttons.** The button
  that picked a file before exporting is gone (the name field and "Export to…"
  cover it), and the one shown after an export now reads "Move to…" with a
  tooltip saying it moves the finished video to another place.
- **The 720p, 1080p and larger resolution presets can be chosen again.** A
  recording smaller than the preset (a small region, say) used to fall back to
  "keep original" whatever you clicked. A larger preset now enlarges the video,
  says so under the buttons and exports with a sharper scaler; a preset equal to
  the source height keeps the original.
- **The video editor no longer hangs when a second recording arrives during
  the restore question.** Opening another recording while the question about an
  unfinished edit was still open left the first load waiting forever. The old
  question is now closed and released, and only an explicit "start fresh" answer
  discards the saved edit.
- **The video export no longer fails after a tempo change.** A speed such as
  1.3x made the output length a fraction of a millisecond, which the export
  refused with an "invalid type" error. The length is now rounded to whole
  milliseconds before it is sent.
- Allow screenshots of the app now works for every capture program, including
  the app's own. The recording bar and the outline around a recorded region stay
  out of recordings whatever this switch says.
- The outline around a region recording now matches the drawn region on
  monitors with different scaling.
- **A start that could not open the database could cost every prompt.** If the
  emergency copy of the prompts was missing at that moment (the state an
  earlier failed save can leave behind), the app came up empty and the next
  save wrote that emptiness over the real data. Such a start now refuses to
  save prompts at all, so everything survives until the database can be read
  again.
- **Moving the data folder could lose the newest changes.** The current state
  was written back to the old folder first, but a failed write (a folder gone
  read-only, a changed permission) was ignored: the older files were carried
  across, the move reported success, and the cleanup afterwards offered to
  delete the only folder that still had the newer state. A failed write now
  cancels the move, and the old folder is only offered for deletion once the
  move has completely succeeded.
- **Taking over an installed setup into the portable app could leave it
  confused** when the copy failed halfway through (a full disk, a file in
  use): the app carried on with the setup it had just replaced, and the next
  save could delete the prompts that had already arrived. It now reloads what
  really landed before reporting the problem.
- **Restoring only the prompts from a backup made with version 2.6.3 or older
  failed completely**, including the prompts that would have come back fine,
  because such a backup's version history predates a column added in 3.1.0.
  Those backups restore again, with the missing detail left empty. Restoring
  a whole backup was never affected.
- Copying with the automatic rotation running leaked a small amount of memory
  each time Windows refused the clipboard.
- **Opening the version history of a long prompt could freeze the window.**
  Every version's word-by-word comparison was computed up front even though
  the rows start collapsed; it is now done when you actually open a row.
- **The screenshot editor silently erased old drawings.** Once you passed the
  undo limit, the oldest step vanished from the picture, a crop or a
  pixelated area included. Everything you draw now stays; only how far back
  undo can walk is limited.
- **The screenshot editor's language, and two more strings, were still
  English** in German and Dutch.
- **Switching off the video controls left the hover bar on the floating
  buttons**, and those buttons ignored the volume, mute, loop and autoplay
  settings entirely; they now follow the same settings as the grid.
- **A failed view switch, edit or duplicate did nothing at all.** The click
  now reports what went wrong instead of quietly leaving the old screen up.
- **A language pack could be installed twice.** The download row stayed
  clickable for a moment after the install had already started.
- **The reminder about outdated recognition packs came back on every start**
  instead of waiting for its interval.
- **Moving the window switched an active prompt chain off.** Dragging the
  window by its own drag region briefly blurs and refocuses it, and that was
  being treated as a real switch away to another app. A chain now only ends
  from its own toggle, cancelling, or finishing.
- **The floating buttons' menus flashed English labels** for a moment in every
  other language, and one of them spelled a word the app is free to rename.
- **The volume slider on a video could be cut off** at the top edge of the
  window; it now opens downwards when there is no room above.
- Clicking a floating button twice in quick succession could copy the same
  prompt twice while the first copy was still in flight.
- A handful of leftovers survived a crash: recognized-text images, the
  language-pack helper file, and the WebView2 setup download were never
  cleaned up. The startup sweep now covers them.
- **A handful of backend error messages always showed in English**, no
  matter the app language (deleting the last view, an empty theme/group/tag
  name, an oversized or corrupt update download, a backup over 512 MB, and a
  few others). They're translated now.
- **The PDF-preview library left every version's copy behind in the temp
  folder.** An update now removes the previous version's cached copy instead
  of accumulating one file per historical version forever.
- **Two high-severity denial-of-service dependencies were pulled in
  transitively** (a quadratic-runtime and a memory-exhaustion issue in an XML
  parser used by an unrelated OS-integration dependency). Routine dependency
  updates resolve both.
- **The bar-hide buttons sat far from the row they collapse.** They now sit
  directly left of Minimize (top) and Save (bottom), lined up with each
  other; Save is now exactly as wide as the Minimize, Maximize and Close row
  above it.
- **"Reset settings" and "Delete all data" wrapped to a second line** in
  several languages, making the button row taller than the rest of the
  dialog. Both buttons now show a single short word, with the full
  description as a tooltip.
- **The theme editor's export and import icons were swapped**: export drew
  a download arrow, import an upload arrow.
- **The installer appeared to close by itself when updating over an existing
  install.** Upgrading or reinstalling silently removes the previous version
  first; the window used to hide itself for as long as that took instead of
  staying visible with a status line. A second issue in the same step could
  let the old version's files still be mid-delete while the new install
  started writing into the same folder.
- **Every expert-menu tooltip carried a line from the last tile you hovered.**
  The tile tooltip's "next entry" line was left in place when the box switched to
  a plain setting hint, so it stayed glued under unrelated tooltips.
- **The editor left an empty band above the colors while rotation was on**, and
  with the Markdown preview switched on the rendered pane kept showing entry 1
  there, which read as a stray field of its own.
- **Picking a sync folder appeared to do nothing.** The folder stayed empty until
  the next unrelated save happened to flush it; the files are now written the
  moment you pick it. The row also shows the real default path instead of the
  word "default", and its reset arrow sits level with the Change button.
- **The trash opened invisibly.** Opening it from the expert menu drew it behind
  the still-open settings panel, so the dialog appeared not to open at all.
- **Prompt data could be written to disk unencrypted without any sign of it.**
  If the database write failed, the recovery file it fell back to was plain,
  readable JSON while every database row is encrypted; the same applied to the
  prompt-name list cached beside each backup. Both are now encrypted like the
  rest, and a failure of the Windows encryption service is written to the log
  instead of silently downgrading storage.
- **Typing in the library search no longer stutters** on large libraries; the
  result list is rebuilt once you pause, not on every keystroke.
- **Window titles in the Alt-Tab switcher were always English.** The floating
  pill, folder, placeholder and quick-launcher windows now carry the app name.
- Importing a file far too large to be a prompt export (a video, a disk image)
  now fails with a clear message instead of trying to load all of it into memory.
- **The tag manager was unreachable until you'd already tagged something.**
  The library's tag bar (the only place "Manage tags" lives) disappeared
  entirely with nothing yet to filter by, so there was no way to discover
  tags exist at all before creating the first one by hand in the editor. The
  button now stays put regardless.
- **Dissolving a grid folder could leave a member invisible or bump another
  folder off its spot.** The cell handed to each returning member never
  accounted for a second folder sharing the same view, since a folder's own
  cell lives outside the normal layout; it could land exactly there.
- **Exporting to CSV could hand Excel or LibreOffice a live formula.** A prompt
  name, text or note starting with `=`, `+`, `-`, `@` or a tab is read as a
  formula the moment the file is reopened there, even though the value was
  correctly CSV-quoted: quoting only protects the CSV syntax, not what the
  spreadsheet does with the cell afterwards. Such a value is now prefixed with
  a single quote on export (the standard fix) and the prefix is removed again
  on the next import into Prompt Saver, so nothing changes for data that never
  leaves this app.
- **A save could look successful and then quietly revert after a restart.** If
  the database write failed (locked or full disk) the change fell back to a
  recovery file that was only ever read back on a completely empty database;
  a normal restart always preferred the older database state instead, silently
  undoing the change. The recovery file is now always checked and retried on
  the next launch. A related case (replacing an attachment could delete the
  old file even though the change that replaced it failed to save, breaking
  the attachment for good) is fixed alongside it.
- **Double-clicking Save (or pressing Enter twice) while saving a prompt could
  create a duplicate.** The Save button had no protection against a second
  click while the first save was still in flight.
- **Moving prompts to another view could make them vanish if the target view
  was full**, or land a prompt on a grid folder's own cell and unexpectedly
  bump the folder aside on the next render. Moving now checks the target has
  room for everything first and shows a clear "grid is full" message instead.
- **The Markdown sync folder could delete your own documents.** If you pointed it
  at a folder that already held Markdown files of your own, they were removed the
  moment sync was switched on. It now only ever touches files it wrote itself, and
  leaves any other Markdown (including notes with their own frontmatter) alone,
  in both directions.
- **A prompt edited through the sync folder gained a blank line** at the end every
  time it was saved.
- **Switching prompt sync on kept going even when its safety backup failed.** It
  now stops, leaves the feature off and says why.
- **Two backups made in the same second overwrote each other**, so one of the two
  recovery points was silently lost.
- **New, restored and folder-imported prompts could land on a grid folder's own
  cell** and stay invisible until the folder was moved.
- **Moving the data folder left a pending change behind.** If a database write had
  failed earlier, the fallback file holding that change was not copied to the new
  location and was then deleted with the old folder.
- **The color picker's history never appeared.** The last five picked colors now
  live in a strip of their own above the hint line, where they can actually be
  clicked; inside the loupe they moved away with the cursor.
- **The editor's text box could be drawn over the color swatches** once the
  placeholder helper above it was expanded.
- **An unreadable recovery file could silently empty your whole library or
  settings** the next time anything saved. It is now left alone and logged
  instead of being treated as "nothing to restore."
- **Undo/restore could report success even when its own safety snapshot
  failed to save**, and several other actions (import, restoring a version,
  favoriting, batch edits, renaming or deleting a tag, recoloring, seeding the
  example prompts) could report success while the write to disk had actually
  failed; each now rolls back cleanly and reports the real error.
- **The prompt-sync folder could save a half-written file** if the app lost
  power mid-write; it now writes through a temp file and an atomic rename.
- **A hand-edited or imported folder position at the far edge of the grid
  could hang the app on startup.** Positions are now kept in range and the
  placement loop always terminates.
- **Emptying the trash could delete a prompt's version history even when the
  trash itself failed to save**, so the prompt came back with no history.
- **Importing a backup from another PC could silently clear your backup
  password**, leaving the next export unprotected with no warning.
- **Pill-button folders never worked on a fresh install** due to an inverted
  setting check.
- **The folder window stayed visible, and could appear in a screenshot,**
  while screen-capture-safe mode hid every other window.
- **Copying a prompt with rotation from a tile, a folder member, or the library
  skipped rotation and always copied the first entry**; the placeholder-fill
  dialog could also fail to appear when only a later entry had a placeholder.
  Rotation also no longer advances on copying an image or file entry.
- The usage-statistics panel grew an extra header every time it was toggled.
- A number field could not be set to `0` (it fell back to the default),
  blocking a GFS backup tier from being turned off entirely.
- The rotation badge ignored the rotation toggle and kept polling in
  the background even with the feature switched off.
- Cached video thumbnails stopped starting or pausing with scroll after the
  library had been re-rendered once.
- A slow response for one prompt's history or rotation state could land in a
  different prompt's editor if you switched prompts quickly.
- The editor could get stuck showing the rotation text list even
  after the feature was switched off.
- A pill hidden with "hide for now" could reappear on its own after being
  unpinned and re-pinned.
- Grid folders with the same name in two different views could merge into
  one, and moving the data folder left backup history behind in the old
  location.
- Leftover snip-preview images and update-staging folders from a crash were
  never cleaned up.
- A failed schema migration on an older database was silently ignored
  instead of being reported.
- Placing a prompt in a second view could duplicate it there once multi-view
  was switched off.
- The folder window did not pick up a changed grid-column count while
  already open.
- Enter inside a choice-style placeholder field could confirm the dialog with a
  stale value, or do nothing at all on a single-option choice.
- The color-history strip's copy failures were silent, and a failed color
  pick reused an unrelated error message.
- Some builds under a different product name still showed English fallback
  text before translations loaded, and Turkish mixed the loanword and the
  localized word for the same thing in the same build.
- A `$` in a rebranded product's text could corrupt the generated identity
  files, and rebrand-generated files could show as changed on a fresh
  checkout due to line-ending drift.
- The icon-only-button check only covered the five static windows, missing
  every dynamically created button; it now covers those too.
- A closing dialog could re-enable the wrong dialog's Cancel button if a
  second one opened while the first was still closing.
- Dragging a color onto a grid folder redrew the entire grid on every
  pointer move.
- The help text had the screen-capture-protection default backwards, and
  documented the wrong syntax for self-filling placeholders.
- **The version-history diff never showed a change if only a prompt's later
  rotation texts changed**: only entry 1 was ever compared, and
  restoring a version left the editor's still-open rotation entries in place,
  so the next save quietly overwrote what had just been restored. Prompts
  with no visible text (images, files, colors) never showed version history
  at all, even though a name change still creates a snapshot for them.
- **The copy-text-size and screenshot/sync-folder path rows always showed
  as "changed"**, permanently offering an undo and matching the "only
  changed" filter, because their stored value was compared against a
  default of a different type.
- **The backup-count and retention rows in the backup dialog had no undo
  arrow at all**, unlike every other expert setting, and the color palette's
  reset button showed even when every color was still the default.
- **Two expert-menu dropdowns paired side by side could look inconsistent**
  when one's label wrapped to a second line and the other's did not; the
  label now always sits above the field in that two-column layout instead.
- **The "Create backup" button was noticeably narrower than "Open in
  Explorer" right below it** in the backup dialog's left column; both now
  match the column width.
- **The expanded backup list showed every prompt name run together in one
  comma-separated line.** It is now a real list, one row per prompt with its
  type and character count; an older backup's cache still made before this
  existed upgrades the next time it is listed.
- **The floating pill's and pill folder's "Edit prompt" button showed no text
  at all** until the window's language finished loading, a brief blank button
  on every open.
- The selected size in a floating pill's size picker always showed white text,
  even on themes where that made it hard to read; it now follows the theme's
  own text color like the rest of the menu.
- **Placing a prompt on the grid could silently do nothing** for a prompt that
  was already a member of a grid folder: the library's "add to layout" icon
  still offered it, since a folder member has no layout entry of its own.
- **Turning off the Favorites feature left its filter reachable in two
  places**: the copy history's star filter and the library's batch
  favorite/unfavorite buttons stayed visible and working.
- **Color filter and picker swatches without a written label had no
  accessible name** for keyboard and screen-reader users.
- Editing an expert-menu path setting (screenshot folder, data folder, sync
  folder) now shows its explanatory tooltip like every other expert row.
- Backup statistics ("average copies" and "copies per day") and the "prompts
  imported" count now use the app's number formatting instead of always the
  English decimal point.
- The password-reveal eye icon in the backup dialog now has a hover tooltip,
  not just a name for screen readers.
- Replacing a prompt's media or attached file while the editor was being
  closed at the same time could throw an error partway through instead of
  quietly doing nothing.
- A handful of remaining error toasts (among them a failed backup) still
  showed the raw English message instead of the translated one.
- **Escape** did not close the help panel, unlike every other panel in the app.
- The journal's favorites-only filter chip disappeared when it was the only
  active filter, making it impossible to turn back off.
- The journal did not redraw its content when the app language changed while
  it was open.
- Restoring a prompt version could overwrite a different prompt's editor if
  you switched away before the restore finished loading.
- Changing a PDF's active page did not count as an unsaved change, so closing
  the editor right after skipped the usual "discard changes?" prompt.
- A pill unpinning itself (its own "Remove floating button" entry) left the tile's context
  menu unaware: it kept offering "Remove floating button" for a prompt that no
  longer had one, and clicking it brought the pill back instead.
- Copying a prompt from a floating pill, the folder window or the tray did not
  update the library's "most used"/"recently used" sort in the main window;
  it stayed frozen at whatever it last saw until the next full reload.
- A fast double click on the same prompt with rotation while picking a chain could
  leave the tile visibly selected with its text silently missing from the
  chain, instead of either staying picked or unpicking cleanly.
- A failed automatic backup used to fail completely silently; it is now logged
  and shown as a toast, the same way a successful one already was.
- Dictation could silently record without ever delivering text, or never
  report that it had stopped, if one of its Windows event hookups failed to
  register; that failure now ends the session with a proper error instead.
- If Windows itself refused a dictation stop request, the app could still show
  "stopped" while the microphone kept recording; it now reports the truth in
  that case.
- A language-pack install whose status file became permanently unreadable
  used to poll forever with no way to give up; it now stops after a generous
  wait and tells you.
- A failed language-pack update notification could go unnoticed for a whole
  check interval instead of retrying on the next scheduled check.
- Restoring the main window from the tray could reappear off-screen or
  straddling a monitor that had since been unplugged or rearranged; it now
  gets the same on-screen check the app already applies at startup.
- The language-pack manager could show a raw internal status word instead of
  translated text for a language that was not yet installed.
- A second click on a language pack's Install button while the elevated
  install was still starting could launch a second concurrent install for the
  same language.
- The preview of a prompt with rotation, fetched right as its rotation state changed
  elsewhere, could briefly land after and silently override the newer state.
- **"Rotate on paste" only worked from the floating
  buttons and folder windows.** Copying the same prompt from the grid, the
  library, the copy history, a hotkey or the tray never started the waiting
  session, so the entry never moved on. It now does, everywhere. Entries that
  contain placeholders are the one exception and still advance on copy.
- **Switching prompt syncing on could report success over an empty folder.** A
  folder that could not be created or written to left the switch on and nothing
  in it; the failure is now reported and the switch goes back off.
- Coloring every tag at once wrote the settings file once per tag. It is one
  write now, and a single invalid color rejects the whole batch instead of
  leaving half the tags colored.
- The copy history could show a copy's time taken from a different copy of the
  same prompt when the list was grouped.
- **The minus, plus and preset buttons on every number field (crop, speed,
  fade, resize and more) announced their accessibility label in whatever
  language the app started in, never the current one**: a screen reader kept
  reading the old language after switching, and in the video editor read a raw
  internal name instead of a translation from the very first launch.
- **The warning that the store is being written unencrypted now offers a way
  out instead of only stating the problem**: it carries a second button that
  saves a manual backup right away, so the data can be secured before anything
  else is written.
- The error log no longer collects noise from the test suite, and trimming it
  keeps the newest entries instead of deleting the whole file once it passes
  its size limit.
- **An account that can never install language packs kept being offered a
  "try again" that could not work.** On a locked-down machine, installing a
  text-recognition or dictation language pack now says plainly that only an
  administrator can do it, with no retry button in that case; a real one-off
  failure still gets to retry. The repeated PowerShell error this used to
  write to the crash log on every check is now logged once per session.
- **A declined admin prompt for a language pack install was treated as final
  too often.** Windows still lets a different administrator's password
  complete the same prompt, so a one-off decline now offers "try again"; only
  a computer whose policy blocks the prompt outright shows the "blocked"
  message with no retry button.
- **The app no longer freezes during a recording while a backup runs.**
- **The compare view could open behind the duplicate finder, the raised
  library or the edit dialog's similar-prompt hint**, and Escape closed
  whichever of those sat underneath it instead of the compare view itself.
  It now always stacks above the dialog it was opened from, and both Tab and
  Escape reach it first.
- **The chain overview strip kept extra space above its title.** The padding
  above the steps is trimmed to match the space it already kept below them.
- **A tile's menu and select button still popped up on hover while a chain
  was running**, competing with the order badge in the same corner. They now
  stay hidden on every tile until the chain ends, unless multi-select is on.
- **The screenshot, recording and video-export folders could be redirected by
  a settings import or a restored backup**, and the video editor's export
  destination and recording cleanup could be pointed at a folder never
  actually chosen through their own dialogs. These folders are now changed
  only through their dedicated pickers, an import or restore can no longer
  touch them, and cleanup only ever counts or removes this app's own
  recordings.
- **Search everything had no title and its recent searches could not be
  removed.** The window now shows a proper title bar above the search field,
  and each remembered search can be deleted on its own or cleared all at
  once.
- **A recording's typed keys went missing from the keyboard overlay after
  reopening it through "Open an existing file"** (the record button's
  right-click, or a library video attachment). That path works on a
  throwaway copy, and only the copy of the video itself used to travel
  there, never its key-overlay data. Reopening a recording this way now
  brings that data along too.
- **The video editor's inserted-video overlay (a picture-in-picture clip
  added through "Add a video") showed nothing at all in the live preview**
  while you worked on it, although it exported correctly; every other
  overlay kind had its own live-preview drawing, this one never did. It now
  plays in the preview too, muted, starting and looping in step with its own
  time range.
- **That same inserted-video overlay could drift out of time with the
  exported result once a cut or a speed change was also on the timeline.**
  The live preview now follows the same output timeline the export itself
  uses.
- **An inserted video overlay was stretched to its box in the live preview**
  instead of keeping its own proportions the way the export does. It is now
  letterboxed in the preview too, with the same black bars export adds.

- **Main window, settings and screenshot editor fixes.** Dropping a tile on a
  folder now sends the folder to the cell the tile left, and the undo offer
  stays with the view it was made in. Switching to the favorites grid clears
  the grid selection. A folder's members behave like the tiles they stand for:
  a fast second click pastes, a click in chain mode adds the prompt to the
  chain, a missing file is flagged, and the prompt's own font, size and text
  color are used. The video folder numbers and the sync readout follow the
  current folder and open, and a running language install stays busy when its dialog is
  reopened. A refused hotkey no longer leaves the field capturing the wrong
  combination, saving a new prompt without text keeps the dialog and what was
  typed, a dictation result arriving late replaces its live partial, a failed
  clipboard inbox clear offers no undo, undoing a resize no longer unlocks
  steps behind the undo limit, a shift-drag of a top crop corner keeps the
  bottom edge still, and a screenshot whose delete failed is not saved twice.
- **A failed still-frame extraction no longer leaves its picture in the temp
  folder, and abandoned ones are swept.** A frame cut from a video that
  failed half way is removed at once; leftovers from a crash are cleaned up
  with the other temporary files.
- **Key overlay and camera recording were shown as on.** Both are off until
  you switch them on, as intended; before, the expert menu showed them on
  while recording ignored them.
- **Usage statistics switch shows its real state.** It showed on while tool use
  was not being counted; it now starts off and counts as soon as you switch it
  on.
- **Tile names no longer wrap while their neighbours stay on one line.** When
  one shared size keeps every name on a single line at no less than 80 % of the
  largest size, all names use it; otherwise long names wrap as before.
- **Tile names in an open folder follow the grid rule.** Members of a tile
  folder share one name size and stay on one line when that costs little,
  instead of some names wrapping while others do not.
- **The Copy button in the placeholder window reads well in every theme.** Its
  white text on the default accent was below the 4.5:1 minimum in the dark,
  neon, cyberpunk and ocean themes; the button now uses the same slightly
  darker accent as the main window's buttons.
- **The video editor's size follows the crop.** The scale fields no longer
  distort a cropped video and the size estimate matches the result.
- **Copying a trimmed recording keeps the microphone voice.** A trim-only
  export mixes both sound tracks and copies the video untouched.
- **The export matches the preview.** The soft frame halo, the narrow-window
  preview and several small trim, mark, still-frame and save faults are fixed.
- **The screenshot editor no longer jumps** when you change the pen size.
- **The undo message stays while the window is dragged** instead of vanishing
  under the pointer.
- **The interface language follows the Windows display language** on first
  start, not the regional format.

### Security

- **Hardening before release.** Updates start reliably even when the Windows
  user name contains characters such as `&`, and the downloaded installer is
  locked against changes until it runs. A shared settings file no longer
  carries anything that would help guess your confidential-prompt password,
  and importing settings only reads the file you picked. The command-line link
  to the running app is private to your Windows account. Network paths are
  refused in a few more places, the ffmpeg download only starts after you
  agreed to it, a copy of ffmpeg you placed in the data folder yourself is set
  aside instead of deleted, and demo mode cannot be switched while a recording
  or a background job runs.
- **Earlier versions of a confidential prompt are sealed too.** Making a prompt
  confidential now also seals its older saved versions, and versions of prompts
  that were already confidential are sealed the next time the vault is unlocked.
  The overwritten plain text is cleared from the database file.
- **Imported prompts can no longer point at network files.** Links to files on
  other machines in an imported prompt pack or a backup are removed, so opening
  the library never makes Windows contact a foreign host. The import says how
  many were removed. A synced folder keeps such links as written, but the app
  never opens them. Drive letters, including mapped network drives, and a data
  or recording folder on a network share keep working.
- **Each window can only use its own functions.** A side window such as the
  floating buttons or the video editor can no longer delete all data or move
  the data folder.
- **Plain text of a confidential prompt does not stay in the sync folder** when
  the prompt was made confidential while syncing was off.
- **Confidential rotating prompts stay out of the clipboard history** also when
  automatic rotation ends or the app quits with a rotation running, and a locked
  vault never hands out the text.
- **The video export can only read the files you added.** Option forms that
  make ffmpeg load a value from a file are refused.
- **ffmpeg is only taken from the app's own folders**, never from the data
  folder, which can be shared with other machines.
- **The crash log keeps no text from your prompts**, only where the error
  happened.
- **The command line refuses more unsafe targets:** an export
  can no longer replace program files beside a portable app, and the command
  name is logged only when it is a real command.
- **"Delete all data" also removes attachments and screenshots** the deleted
  prompts used, and clears the deleted rows from the database file.
- **Updates are signed.** Every installer ships with a signature made by the
  publisher's own key, and the updater refuses a download whose signature does
  not match, even when the release page and its checksum were replaced.
- **Confidential prompts stay out of the clipboard history.** Copying a
  confidential prompt marks the text so Windows keeps it out of the clipboard
  history (Win+V) and out of the cloud clipboard on your other devices.
- **The vault key leaves memory when the vault locks.** The key and the working
  copy of the password are wiped when the vault locks or times out, and the
  Windows encryption buffers are cleared after use.
- **Media commands only touch the app's own files.** Video export, batch export,
  the recording folder cleanup and the duration readout refuse files outside the
  recording folder and the editor's own work copies, and the cleanup deletes only
  the files its confirmation listed.
- **Confidential text leaves no copies behind.** A synced prompt that becomes
  confidential loses its plain text file in the sync folder, and a password typed
  into a dialog is cleared when the dialog closes.

- **Confidential prompts stay out of statistics and similarity hints.** An
  unnamed confidential prompt no longer shows a piece of its stored text as its
  name in the statistics or their export, and it is never offered as "similar
  to" another prompt.
- **Tighter checks on outside input.** A folder import only reads files inside
  the chosen folder, and a clipboard entry from another program is size-checked
  before it is read.

- **The update check now asks for permission on first launch; nothing goes
  online before you answer.** Installs that already had the update check on or
  off keep their choice.
- **Imports and restores can no longer grant consent or lift locks.** A
  settings file, a full import or a backup restore (in the app and on the
  command line) keeps this computer's own value for the online speech
  consent, the data folder lock and the clipboard secret skipping.

- **`settings set` can no longer change access settings.** The command line
  refuses folder locations, the vault keys, the backup password and the
  clipboard watcher switches; they stay changeable in the app only.

- **A settings or backup file can no longer switch on machine features.**
  Importing settings from a file, or restoring a backup file, leaves the
  autostart entry, the backup password and the folder locations exactly as
  this computer has them. The import preview says how many entries were
  skipped.
- **The WebView2 runtime download is now checked for Microsoft's signature**
  before it is run. It is the one file the app may have to fetch before its
  own window exists, and until now only the connection vouched for it.
- **The updater refuses to install an older version than the one you are
  running.** The download was already rejected unless its checksum matched;
  the version itself is now re-checked as well.
- **You are now told when your data cannot be encrypted.** Windows seals the
  database with per-account encryption; on the rare machine where it refuses
  (a damaged user profile), the app keeps saving in readable form rather than
  losing the data, but that used to be noted in the error log and nowhere the
  user would see it. It now says so in a dialog at startup and keeps a
  permanent warning row at the top of the privacy settings for as long as it
  is true, with no switch to silence it. The next save that succeeds seals
  everything again by itself.
- **Backups are now off-limits to the app's own page.** Attached pictures, videos
  and PDFs may live in any folder you pick, so the window is allowed to read
  files by path, with the database and its settings files excluded by name.
  Backup snapshots and exported `.psb` files hold the same data and were not on
  that list; they are now. Nothing about attachments changes.
- **The script behind an elevated language-pack install is now protected
  against being swapped out from under it.** It briefly lived at a predictable
  path in the temp folder before the elevated process read it back; another
  program running as you could in theory have replaced it in that window and
  had its own code run with the permission you were about to grant.
- **Restoring a backup no longer proceeds if its own undo point could not be
  written.** It used to overwrite your live data even when that safety
  snapshot silently failed, leaving nothing to fall back to.
- **"Delete all data", clearing the copy history, and clearing or dismissing
  clipboard-inbox entries now tell you when something could not actually be
  removed**, instead of always reporting success while the data stayed on
  disk.
- **The emergency "purge from all backups" button (clipboard inbox) now
  reports snapshots it could not confirm were scrubbed**, instead of only
  counting the ones it definitely cleaned.
- Two dictation sessions started in quick succession could both begin
  recording; the first one then had no way to be stopped from the app.
- **You are now told when your saved settings cannot be read back.** The same
  protection the database already had for prompts now covers settings too: an
  unreadable or corrupted settings entry is never silently replaced with
  defaults on the next save. A permanent warning row appears in the privacy
  settings for as long as it is true, with no switch to silence it, and a
  factory reset or restoring a backup's settings clears it.
- **A hung background task (a stuck language-pack check, for example) could
  delay every other periodic task behind it** (settings saves, automatic
  backups, the update check) for as long as it stayed stuck. Each now runs on
  its own thread, so one stuck task can no longer hold up the others.
- **Dictation started right after a previous one no longer picks up the
  earlier session's last sentence or gets stuck on listening.**
- Update check, update download, PDF previews and clipboard-image reads no
  longer occupy the app's async runtime while they run.
- Copying an edited screenshot to the clipboard and saving one to disk now
  reject an oversized image up front, the same protection OCR already had.
- Confirming a CSV/TXT import now refuses if the file changed after the
  preview was shown, instead of importing something you never actually saw.
- **You are now told when a settings change could not be saved to disk**
  (a full data folder, missing write permission). The change still applies for
  the rest of the session, but a dialog says it will be lost on restart, and a
  permanent warning row stays in the privacy settings for as long as the next
  save keeps failing, clearing itself the moment one succeeds again.
- **A single prompt can now be marked confidential.** Its text and any
  variants are then encrypted with a vault password, asked once per session
  the first time a confidential prompt is opened or copied, and forgotten
  again on quit or after an idle timeout you can set (default: only on quit).
  Forgetting that password means those entries are lost for good, with no
  recovery, and the setup dialog says so before it lets you continue. A
  locked confidential prompt shows a redacted bar instead of its name, does
  not copy, and stays out of search, Markdown sync, and a plain export by
  default; export can keep it encrypted instead, and a full backup always
  does. Uses the same encryption as encrypted backups, with its own password.
- The recording canvas size limit and capture mode are now range-checked and
  restricted to known values in the app itself, not only in the expert menu,
  so an imported settings file cannot push either past what the menu allows.
- Video export and the recordings-folder tools (cleanup, discard, restore) now
  check every destination and folder argument against one the app itself
  resolved (a save dialog it ran, the configured recording folder, or the
  source file's own folder), instead of trusting that argument on its own.
  Converting, saving and copying a recording now require the same proof for
  their source file, and the screenshot, video-export, recording, sync and
  data folder settings now only accept a folder just returned by the app's
  own picker dialog (or the built-in default), instead of any string. Each
  picked folder is now also tied to the one setting it was picked for, so it
  cannot be spent on a different setting's own dialog. Exporting a video
  opened from outside the app, or a library attachment, now offers the
  export-folder picker instead of refusing outright, and "Save as" after an
  export accepts that export's own output alongside an ordinary recording. A
  sync-folder switch the backend actually refused now says so and keeps
  showing the folder still in effect, instead of a misleading "old folder
  kept" message.
- The crash log's folder-name scrubbing now handles a folder name that
  contains spaces and no longer skips the rest of an older log file over one
  broken byte in a single line. The error log's per-entry origin label is now
  restricted to a fixed, known set instead of accepting any text.
- Corrected the help text's count of the app's own network activity: it now
  also names the update download itself, the GitHub link from the logo or
  version label, and the Windows language-pack install.
- **"All on", the profiles and the resets in the expert menu no longer flip the
  switches that have their own confirmation.** The Markdown sync is skipped by
  "All on", and demo mode is never written by a profile or a reset, so a running
  demo session also survives "Reset expert menu".
- **Editor drafts are stored encrypted, and a confidential prompt is never
  drafted.** The automatic draft of the open editor is sealed for your Windows
  account like the prompts themselves, so a revealed confidential prompt no
  longer lands in the data file or in a backup as plain text. Drafts saved by
  an earlier version still load, and a prompt turned confidential loses its
  draft.
- **The key overlay record next to a screen recording is stored encrypted.**
  The keys typed during a recording are sealed for your Windows account; older
  recordings with a plain record still open.
- **Uninstalling with "delete my data" also removes the temporary working
  files.** Picture crops, filmstrips and working copies in the temp folder go
  with it, and closing the app now removes its own working copies at once.
- **Switching off the picture text index erases it.** The text read out of
  attached pictures for searching is removed from every prompt (and the
  trash) the moment "Index text inside attached pictures for search" goes off, not only hidden.
- **Switching off the clipboard collector asks what to do with what it
  gathered.** Keep it or delete it; closing the question keeps it.
- **Saved editor work for pictures and videos is stored encrypted.** The
  remembered edits (including text overlays) and the file path they belong to
  are sealed for your Windows account; work saved by an earlier version still
  loads and is replaced in the new form on the next save.

### Removed

- **The three-dot button on tiles.** Tiles no longer show the three-dot button;
  right-click opens the tile menu.
- **Eight themes are gone**: Gradient, Sunset, Forest, Midnight, Retro, Lavender,
  Candy and Coffee. Eight remain: System, Light, Dark, Programmer, Neon Violet,
  Ocean, Cyberpunk and Black & White, each covering something the others do not.
  An installation set to one of the removed themes (or a custom theme built on
  one) falls back to System; the theme editor still reproduces any of the old
  looks from a kept base.
- **The count badge on folders**, both in the grid and on the floating folder
  icon. The preview identifies the folder and the tooltip names its members, so
  the number only covered a preview cell.
- **Nine UI languages are gone**: French, Hindi, Indonesian, Vietnamese, Czech,
  Ukrainian, Swedish, Russian and Korean. Eleven remain: English, German,
  Spanish, Italian, Portuguese, Polish, Chinese, Japanese, Dutch, Turkish and
  Romanian, along with their installer translations. An installation still set
  to one of the removed languages falls back to English and shows "Automatic" in
  the language picker; nothing else about it changes.
- **The floating-button entry in a tile's menu could name the wrong action.**
  Right after pinning a prompt, opening the same menu again still offered "Show
  floating button". And once a pill had been dismissed with "Hide until
  restart", the menu correctly offered "Remove floating button" but the click
  brought the button back instead of removing it. The entry now always names
  what a click really does.
- **Dragging a file-backed prompt out of a floating button or a floating folder**
  handed the receiving app a broken path when the file name contained a `?` or a
  `#`: most apps cut the path off at that character. Dragging from the main
  window was already correct; all three now build the reference the same way.
- **Installing a language pack briefly flashed a PowerShell console.** The
  elevated install now runs fully hidden; only the admin-rights prompt itself
  still appears. The language pack dialog also got a clearer row layout: the
  language name is now the most prominent thing in its row, with the size in
  its own column and the state shown as a small chip.
- **Screen recordings can stop themselves at a length or file size you set.**
  Two new expert-menu limits, off by default, end a recording cleanly with a
  message instead of letting it run forever or fill the disk.
- **A low-disk warning now also appears while a recording is running,** not
  only before it starts, with its own icon in the recording bar.
- **Settings can be exported to a file and imported back,** for carrying your
  switches, values and text fields to another machine without prompts or
  hotkeys coming along. Importing shows a preview of what will change first.

- **Rarely used fine-tuning values are gone from the expert menu.** Internal
  timers and retry counts, size limits and pixel values nobody could judge
  without reading the code are no longer settings; the app keeps using their
  previous defaults.
- **The switch that hid the pin button.** The always-on-top pin in the
  header is always there; Settings keeps its own switch.
- **The red caution line.** The warning text at the top of the expert menu is gone.
- **Quick profiles.** The Quiet / Standard / All on buttons above the expert menu are gone; Reset stays.
- **Ten copy history switches.** The expert switches for the search field, the type, color and tag filters, the two columns, the group button, both sort arrows and the clear button are gone; those controls are always there.
- **Two header switches.** The expert switches for the header divider lines and the accent-tinted header are gone; the dividers are always shown and the header is never tinted. The expert menu no longer lists the logo, title and bar-button switches; they stay in the top bar right-click menu.
- **Four technical limits.** The largest recording area (8192 px), the number of recordings a batch export encodes at once (one), the largest file the editors open (2048 MB) and the most extra videos in one project (ten) are no longer expert settings; they keep their previous defaults.
- **Seven floating-button and folder tunables.** The expert rows for the minimum text-button width, the media button border width, the merge distance, the button folder tile size, the columns of an open button folder and the hover time and columns of a tile folder are gone; the button text size, opacity and the park cleanup stay. Each keeps its previous default.
- **Two rotation timing rows.** The pause between two counted pastes (250 ms) and the length of an automatic cycling session (60 minutes) are fixed; the tooltip of the automatic cycling switch no longer points to settings below it.
- **The language dropdowns no longer end in a Manage entry.** The text recognition and dictation language dropdowns list only languages; the Manage languages button below them opens the dialog.
- **Twenty editor defaults.** The video editor's starting export format, quality, resolution and tab, its fade length, bitrates and starting overlay values, and the zoom step, largest zoom, snap distance, duplicate offset and number step of both editors are fixed; the editors still remember your last export choice and the last values you used for each overlay.
- **Fewer video formats.** MOV, MKV, animated WebP and APNG are gone from recording and export; a saved choice falls back to MP4.
- **TIFF screenshots.** TIFF is gone from the screenshot format choice and the save dialog; a saved choice falls back to PNG.
- **The "Copied!" font choice.** The text of the confirmation always uses the normal font; its size is now Small, Medium or Large (Large fills the tile or button, as before) instead of a pixel list, and a saved size falls back to Large.
- **The expert menu is shorter.** 11 pure size and timing values are now fixed at their defaults.
- **Rarely used visual effects are gone.** Blur tiles until hover and its blur strength, grayscale media, hidden tile names, accent-colored scrollbars and smooth scrolling are removed; frosted glass, blurred media and the text shadow stay.
- **The help window no longer carries a "?" button.** All shortcuts stay one click away under "All shortcuts" in Settings.
- **The expert menu is shorter again.** 44 fine-tuning values and safety-net switches are now fixed at their defaults.
- **Two more expert switches.** Dragging to reorder tiles and to rearrange favorites is always on.

### Changed

- **Clearer tile badges.** The file type and hotkey badges on a tile are larger, and a prompt's hotkey now also shows in the tile tooltip.
- **Tidier top bar.** Library, search, chain, pin and settings stay; the tag filter sits at the end of the view tabs, and hiding the top bar moved to the right-click menu of the gear and the top bar.
- **Calmer tiles.** Hovering a tile shows only its menu button; select through the menu or Ctrl+click.
- **Tile menu.** Right-click now offers Copy, Favorite, Select and Start chain, every entry has an icon, entries are grouped, and Delete sits apart at the bottom in red.
- **Clearer bar arrows.** The hide and show arrows of the bars now point onto a line, and each one is named after its bar (input bar, top bar).
- **Disabled buttons look disabled.** A grayed-out main button, like Save with nothing typed, is now plain gray instead of a faded accent color.
- **The input field names its shortcut.** The placeholder of the input field now says which keys save the prompt (Ctrl+Enter), in the language of the app.
- **Grid folders look like tiles.** A folder in the grid is now a normal card with a flat 2 by 2 preview and its name at the bottom, instead of a smaller rounded plate.
- **Cleaner help diagrams.** The placeholder diagram marks each part of the markup with a bracket that sits exactly under it, and the other help diagrams use larger labels and stay inside their frame.
- **Library close button in its corner.** The library's close button stays in the top right corner; the actions of each tab sit on their own line below the tabs.
- **Fading view tabs.** When the window is too narrow for all view tabs, the hidden side fades out instead of cutting a tab off.
- **Editor buttons at the dialog edge.** On a small window the Delete and Save row of the editor sits at the very bottom of the dialog, with no field showing below it.
- **Full-size tiles in an open grid folder.** The prompts in an open folder are as big as the tiles in the grid, with the same text size, and only shrink when the window is too narrow for three side by side.
- The clipboard inbox is part of the copy history now: one list with a filter
  for copies made in the app and elsewhere.
- The expert switch that kept the buttons of disabled features in the toolbar
  is gone: the two buttons it kept now live in the library.
- The copy history is a tab of the library; its header button is gone.
- Typing in the tray menu's search field opens the quick launcher with what you typed.
- The grid's selection bar offers the same core actions as the library's, in the same order: favorites, tags, archive and export.
- Fewer dialogs: the licenses open inside About, what's new shows in the update dialog, and keyboard shortcuts and global hotkeys share one dialog.
- The recording bar and the camera window react to keys: Space pauses or resumes, Esc stops (the camera window closes with Esc when nothing is recording).
- Pause and stop look the same in the camera window as on the recording bar: round buttons that turn red only when you hover Stop, each with a tooltip.
- Placeholders are always asked for in their own small window; the dialog inside the main window is gone.
- The keyboard shortcut overview lists every window: view switching, quick launcher, tray menu, placeholder window, floating buttons, screenshot selection, recording bar and camera.
- The video editor's actions read like the screenshot editor's: Cancel, Save as, Copy, then Export.
- The dialog after a recording shows Discard, Save and Attach; editing, Save as, Copy and the folder choice sit under More.
- Fewer interruptions: skipping the tour, a found FFmpeg, a moved data folder and a cropped recording are reported in a short notice instead of a dialog.
- Merging two tags asks only for the target and can be undone.
- Deleting a prompt takes one click; an Undo notice brings it back, and the trash keeps it as before.
- **The small buttons on a tile no longer show a tooltip.** Select, start a
  chain and the actions menu stay quiet on hover; screen readers still get
  their names.
- **Several expert-menu rows moved next to the feature they belong to.** The
  chain settings have their own "Chain" group, the recording cleanup rows sit
  under "Screen recording", the temporary-export lifetime under "Video editor",
  the image-text index fill action under "Library", the floating-button recall
  action under "Floating buttons & button folders", and the grid border, the view
  limit and the grid size limit under "Views and quick grid". Rows that only
  matter with a switch on now hide with it and step in under it, including the
  color pickers and the fixed-value list. The "Tiles & copying" group is now
  just "Tiles".
- **The safety backup before Reset settings and before Delete all data is now
  on by default**, and split into two separate switches so either case can be
  turned off on its own.
- **A prompt hotkey now also pastes into the previously focused app by
  default.** A saved choice to have it off is kept.
- **Every expert-menu row's "changed" tooltip no longer shows when it was last
  changed.** The undo arrow and the "only changed" filter stay exactly as
  before; only the date/time line is gone.
- **"Hide window after copy" is a renamed internal setting.** If you had
  turned it on, it resets to its default (off) this one time; everything
  else about it is unchanged. Multiple views and the quick grid size now
  have their own "Views and quick grid" group instead of sitting among plain
  toolbar-visibility switches.
- The help tip line now sits behind a lightbulb icon instead of a text prefix,
  and the warning line above the expert menu is shorter and carries a warning
  icon.
- The product name now lives in one generated file per layer instead of being
  spelled out across the code, the interface and the build scripts. Nothing about
  the app changes: it keeps the same data folder, autostart entry and update
  source, and a unit test pins every one of those values.
- **The expert menu has a new "Capture" tab** for everything to do with
  capturing the screen: screenshots and their editor, text recognition, the
  color picker, screen recording and the video editor now have their own
  fine-grained groups there instead of sharing one long list under Features.
  No setting was removed or renamed, only regrouped, so every saved value keeps
  reading back exactly as before.
- **The screenshot editor's zoom step and maximum zoom are now tunable in the
  expert menu** and match the video editor's own defaults, replacing its
  separate hardcoded values.
- **The duplicate finder's compare view now shows one "keep this one" button
  under each entry** instead of a row of identical buttons below both columns.
- **The duplicate finder also has a shortcut in the header of All prompts**,
  next to sort, alongside its existing shortcuts in the settings dialog and
  the expert menu.
- The three export format entries now just read "CSV", "TXT" and "JSON",
  each already sitting next to its own export button.
- **Chaining moved from the Copying group to Tiles & copying in the expert
  menu**, next to the other tile settings, so the chain icon on a tile is
  easier to find. No setting was removed or renamed, only regrouped.
- White text on light colors gets a dark halo so it stays readable; the
  threshold for black text is unchanged. The halo now starts at 75 percent
  strength instead of 85 (the slider is unchanged).
- The caution line in the expert menu now sits centered and in red at the top
  of the page, stays visible while searching, and reads "Changes here can lead
  to unexpected behavior."
- The right-click menu no longer has "Compare with"; comparing two entries
  stays in the library and in the duplicate finder.
- Rescan in the duplicate finder now shows a small spinning ring for at least a
  second, so you can see it ran, and a second click while it works is ignored.
- A chain now survives switching to another program: the picks stay, locked or
  not, until you click the chain button again or paste with Ctrl+V in the app.
- The steps in the chain overview now reorder by dragging (it did not work
  reliably before) and a right-click removes a step; the clipboard text is
  rebuilt after either change.
- An inserted video overlay now starts at its own beginning and stays in
  sync with its own sound, instead of showing a later moment of the clip
  while the sound played from the start.
- **Closing the window keeps the app running.** A new install now hides to the
  tray on close, so floating buttons, the tray menu and the hotkeys keep
  working; the one-time hint on the first close is gone. Existing installs
  keep their setting.
- **Shorter retention for new installs.** Copy history is kept 30 days and
  unused recordings 90 days by default. Existing installs keep everything as
  before.
- **Confidential entries lock after 15 minutes.** The vault now locks again
  after 15 minutes by default instead of only on quit; a value you set
  yourself is kept.
- **Markdown preview, notes and search focus ship on.** The editor's Markdown
  preview and private notes are on by default, and opening the library puts
  the cursor in its search field. A switch you changed yourself stays as it
  is.
- **Quieter defaults.** Tile videos no longer autoplay or loop. A switch you
  changed yourself stays as it is.
- **Interface and icon size live only in Settings.** The duplicate sliders
  in the expert menu are gone; the two size choices in Settings set the same
  values.
- **One switch for the favorites view.** The settings switch and the expert
  switch for the favorites star are now the same setting.
- **Close after copy is one button.** The library's own button decides and
  remembers it; the two expert switches for it are gone.
- **One length for the copy history.** The window lists what the history
  keeps; the separate row limit is gone.
- **One screenshot quality.** The expert menu keeps only the quality that is
  saved, copied and exported; the preview quality is fixed.
- **One number for every search list.** Library suggestions, Search
  everything and the quick launcher share one entry limit (8 by default);
  the five separate limits are gone.
- **Fewer switches in the expert menu.** The copy bubble, the undo button, the
  editor's draft autosave and the tooltip delay are each one number now;
  setting it to Off turns the feature off.
- **Tooltips have four settings.** On or off, delay, width, and notes in the
  tooltip; the rest is fixed at its old default.
- **Updates have two settings.** Auto update and its interval sit together in
  Settings, and Never turns the automatic check off; the three expert switches
  for updates are gone.
- **Two hover settings.** Dim until hovered (tiles, media and the top bar
  together) and lift on hover are one number each; 0 turns them off.
- **One tile style instead of seven switches.** Bold, uppercase, monospace,
  italic, shadowed names, compact and gradient tiles are one choice now. If you
  had several on, the first of them in that order is kept.
- **The screenshot editor remembers tool sizes.** Each tool starts with the size
  you used last; the twelve default-size sliders are gone.
- **Expert menu regrouped.** Screen recording, while recording and camera
  recording are separate groups, the library splits into Search and Display,
  colors and media moved into their neighbours, and the header's right-click
  list only shows or hides buttons.
- **Quick grid fields are off by default.** The columns and rows fields in the
  header are off by default; the grid size is set from the view tab's
  right-click menu or a right-click on an empty spot of the grid.
- **Notices above the grid share one line.** Only the most important one
  shows, a counter beside it steps through the rest.
- **The composer button tooltips name their right-click function.** The
  screenshot, screen recording and attach file buttons now say what a right-
  click does, like the color picker already did.
- **Backup save and import moved into the backup manager.** Saving a backup to
  a file and importing one moved into the backup manager; the settings row
  keeps import, folder import and export.
- **Start in the background only shows while autostart is on.** The switch is
  hidden with autostart off and the settings search does not offer it; your
  saved choice stays.
- **Image, GIF and video rows in the library have the full right-click menu.**
  The same entries as a tile, plus Edit image for pictures; Open a file in the
  editor stays on the screenshot and record buttons.
- **The rotation switch sits above the entry list.** The switch for rotation
  texts is right above the entry list in the editor instead of under Advanced
  options.
- **The library has one name.** The list of every prompt is called the library everywhere: header button, window title, settings and help. The "All hotkeys" list names the global hotkey after what it opens, the quick launcher.
- **Clearer danger buttons in the settings.** The two buttons at the bottom of the settings now say "Reset settings" and "Delete all data", and their tooltips say what is kept.
- **Placeholders read as [name] in previews.** Library and history rows, search results, the trash, the quick launcher and the tile tooltip show `[name]` instead of the raw `{#{name}#}` text.
- **Close after copy is a checkbox.** In the library header the option is a plain checkbox with its label instead of a button that looks like a tab.
- **The color filter lists only colors in use.** The library and the copy history show a dot for each color a prompt really has, and hide the row when fewer than two colors are used.
- **The archive chip says Archive.** The filter chip that shows archived prompts in the library carries its name instead of a small picture.
- **Aligned titles in the library and the copy history.** Rows with a color dot now start their title at the same place as rows with a picture or video thumbnail.
- **The count sits in the library tab.** The number of prompts (or "3 of 12" while a filter is on) is shown next to the Prompts and Copy history tab names instead of in the header.
- **The expert menu grows with the window.** On a wide window the dialog opens up to 1280 pixels and the groups sit side by side; a narrow window keeps the single column.
- **The expert menu tabs stay on one line.** On a narrow window the tab bar scrolls sideways instead of wrapping onto a second row.
- **A legend for the dot in the expert menu.** The row above the tabs now says what the small dot beside a setting means: it ships switched off.
- **Seconds, words and megabytes in the expert menu.** Times that used to read in milliseconds now read in seconds (for example 0.08 s), the attachment preview size reads as roughly that many words, and the error log size reads in megabytes. The stored values are unchanged.
- **Zero hours reads Never.** The delay after which parked buttons are hidden shows "Never" at 0 instead of "0h".
- **One list in the copy history.** A sort field switches between Recently copied and Most used (top 20) instead of showing two columns side by side.
- **Copy history filters in two rows.** The source (All, In the app, Elsewhere) is a select beside the search field; the type chips and colors share the second row, with a single All chip.
- **The history search says what it searches.** The field reads "Search copy history…" instead of the library wording.
- **Deleting copies from other apps out of the backups moved into the clear dialog.** The extra button is gone. Clearing the copy history while copies from other apps are listed now offers a box in the confirmation to remove them from every backup too; it starts unticked and, if ticked, cannot be undone. With the confirmation switched off, backups are never touched.
- **The other-apps switch says its state.** The power button in the copy history now reads "Other apps: on" or "Other apps: off" next to the icon.
- **Plain times in the copy history.** Entries copied today read "5 minutes ago" or "2 hours ago"; older ones keep the short date and time, and hovering shows the full stamp. Copies from other apps use the same wording.
- **Copies from other apps use icons.** In the copy history such an entry copies when you click it, and carries two icons, save as a prompt and dismiss, in place of the three text buttons.
- **Font and tile text size under Advanced options.** The two selects for a prompt's font and tile text size moved from under the name into the editor's Advanced options, which is now always there.
- **The microphone sits next to the counter.** In the editor the dictation button is no longer a row of its own above the text: it sits at the right of the length counter, directly under the prompt text.
- **A label over the prompt text.** The editor names the prompt text field with a visible "Prompt text" label; it is hidden for image and file prompts and while rotation is on.
- **The prompt text comes first in the editor.** The text field now sits directly under the name; placeholders, rotation, the private note and the colors follow below it, and the note starts as a single line.
- **The note field explains itself in its placeholder.** The editor's note field says "Private note, never copied" as its placeholder; the extra tooltip that popped up over it when the editor opened is gone.
- **A one-line color row in the editor.** The editor shows no color, the free picker, the colors your prompts already use and a "More colors" button that opens the whole palette.
- **The take-over question names the real button.** The portable take-over dialog now says which button leaves the portable version empty (for example "Start empty") instead of a Yes/No answer that did not match the buttons.
- **"Do not ask again" starts unticked.** In the portable take-over dialog the box is no longer ticked beforehand, so leaving it alone asks again next time.
- **Settings in titled sections.** The settings page is split into Appearance, Behavior, Data and System, each with its own heading and a thin line between them.
- **Reset and delete buttons stand out.** Reset settings and Delete all data now sit in their own section at the bottom of the settings page and are red even when the pointer is elsewhere. Clicking them still needs a second click to confirm.
- **Export format next to Export.** In the settings, the format choice now sits to the right of the Export button instead of in front of it.
- **System in one line.** In the System section the version status, About, the check button, the auto-update switch and the check interval share one line, and an available update reads as a short "Update v2.8.0".
- **The favorites view switch is only in Settings.** The expert menu no longer repeats it; the favorites rows there still appear only while the favorites feature and the view are on.
- **Help is a question-mark button in the settings head.** It sits beside the close button and is reachable from the expert menu page too; the Expert menu button now has its row to itself.
- **A shorter label for the screenshot switch.** The setting now reads "Always save screenshots"; its tooltip still explains the Screenshots folder.
- **Clearer recording hotkey rows.** The two switches now read "Stop recording with a hotkey" and "Pause recording with a hotkey", and the capture field under each is labelled "Key combination".
- **The tile menu fits small windows.** Right-clicking a tile near the bottom of a small window now moves the menu up so every entry, down to Delete, is in view, instead of cutting the list off behind a scroll bar.
- **Help names the right way to create a tile.** The first help article no longer points at the plus button, which creates a view; it says to double-click an empty cell or type into the box at the bottom and press Save.
- **Light tile colors get dark text.** Orange, yellow, green, teal and light blue tiles (and the same colors on view tabs, folders and floating buttons) now show dark text by default, which reads better than white there; darker colors keep white text with its shadow. The same rule picks the glyph color in the tray menu. A threshold you set yourself in the expert menu is kept.
- **Sizes use your language's number format.** File sizes in the backup list, the storage figures, the video export estimate and the recording bar now write the decimal separator of the UI language, for example "572,2 MB" in German instead of "572.2 MB".
- **The Black & White theme is gone.** If you used it, the app switches to Light, and a custom theme built on it keeps its colors on a Light base.
- **The preview keeps its size in a narrow video editor window.** The preview takes at least 40 % of the height and stays on top while the controls scroll below it.
- **Grouped buttons in the video editor tool row.** The cut buttons are grouped, Fit is an icon and Export frame sits next to the frame number.
- **Export is a button at the top of the video editor.** It sits in the title bar instead of being a third tab and opens the export settings.
- **Clearer clip start and end in the video editor.** The two fields are compact and now read "Clip start" and "Clip end"; the buttons that only mark a selection say "Selection from here" and "Selection to here" in German.
- **The video editor timeline shows the whole recording when it opens.** This also holds for long videos, and the ruler labels stay readable at the lower zoom.
- **The video editor frame counter reads "Frame 1".** The counter says the word and counts from 1 instead of showing "#0".
- **Labelled volume sliders in the video editor.** The two sliders are named System and Mic, and a muted track shows a struck-through icon, so muted and missing no longer look alike.
- **A Troubleshooting group in the expert menu.** Switches and caps meant for finding a fault (multiple instances, data folder lock, demo mode, automatic clean-up of broken recordings with its clean up now button, filling in media info, error log size, how long finished jobs stay listed) moved to the last group of the System tab, which starts folded.
- **Recording bar: Discard sits apart at the end.** The split button has a scissors icon and a clearer tooltip.
- **The recording bar's warning says what it warns about.** The red triangle now carries a short text, such as "Hotkey blocked" or "Disk almost full".
- **The camera window always shows its recording folder.** A folder button next to the path changes it, and a failing lookup of the default folder no longer drops the other saved settings.
- **The quick launcher preview shows plain text.** The one-line preview under each prompt name no longer shows Markdown marks such as # or **.
- **The quick launcher shows its keys.** A footer lists Enter, the arrow keys and Esc.
- **Open and Quit are set apart in the tray menu.** They sit below the prompts with a small icon each, and Quit comes last behind its own line.
- **Usage statistics have their own window.** It opens from Settings and shows the number of prompts, the copies of the last 7 days, the most used prompts by name (a list of 5, 10 or 20) and the never used ones. The backups window opens with the backups first.
- **Hotkey fields have a small X to remove the shortcut.** It replaces the Clear button next to each hotkey field and shows only while a shortcut is set.
- **Settings list one switch per row.** Screenshot saving has its own Capture section.
- **One Import button in the settings.** It opens a small menu with From file and From folder instead of two separate buttons.
- **Export preselects JSON,** the format that keeps every prompt detail.
- **The expert menu button has its normal size** and sits at the left edge instead of spanning the whole settings dialog.
- **The update interval sits right beside the Auto update switch** and only shows while it is on.
- **The theme editor opens from a “Custom theme…” entry** at the end of the theme list instead of an unlabelled palette button.
- **The font choice in Settings is now labelled Tile font.**
- **Icon size moved from Settings to the expert menu** (Appearance, Sizes).
- **German: one German word per thing throughout** (Tastenkürzel, Sicherung, Kurzinfo, Symbol, Design).
- **The help is organized like the expert menu:** Basics, Features, Capture, Tiles, Appearance, Library & copy history, System & data.
- **Help texts are shorter:** one sentence per step, special cases on their own line.
- **Tile folders and button folders are now simply folders.** One name and one switch in the expert menu; a tile folder and a button folder still stay separate.
- **The archive shows itself as the tag it is.** The library chip carries the tag's name, and its switch moved next to the tag settings in the expert menu.
- **The library no longer filters by tile color.** Colors are for looks only; the type, favorite and tag filters stay.
- **Placeholders have one short spelling.** {?Name}, {?Name=default}, {?Name|A, B} and {?@date}. Prompts, history, trash and imports with the old {#{…}#} spelling are converted automatically.
- Attachment preview size is a choice of short, medium or long instead of a slider.
- **The expert menu reset sits in its own "Reset" group** at the end of the System tab: one full-width button with a line saying your prompts stay, found by the expert search.
- **The tag filter popup fits its chips.** A few tags no longer leave an empty column.
- **Hiding the input bar** moved into the toolbar right-click menu, under hiding the top bar; the small button next to Save is gone.
- **The header logo is plain branding.** It no longer opens the project page; the About window keeps that link.
- **The settings window is one compact list.** Small headings instead of divider lines, the switches in two columns and tighter controls make it about a third shorter; the Expert menu button moved into the System line.
- **The introduction tour is four pages.** The last page with the feature switches is gone; the tour changes no setting and every feature keeps its default. The window is only as tall as the drawing pages.
- **Screen capture uses no third-party package.** Window detection, window
  capture and the app name in file names run on the app's own Windows code.
- **Dependencies updated.** A newer toolchain and the ureq 3 network library;
  one version of the Windows API crate throughout.
- **The credits list only what ships,** one row per name with all its versions.

## 2.6.3 (2026-07-26)

The backups window grew up: automatic backups can be switched off and now keep
running while the app is open, retention gained a yearly tier, and the page was
rebuilt in two columns. The statistics were trimmed to the numbers that actually
say something, and fourteen tooltips finally describe the setting they sit on.

### Added
- **Automatic backups have an off switch**, right in the backups window, and they
  keep running while the app is open instead of only at launch. Switching them off
  or changing the interval takes effect straight away, without a restart.
- **Yearly retention**: smart retention (formerly "retention by period") keeps a
  number of backups per day, week, month **and year**, as a compact block of four
  fields.
- **Remove password**: a button of its own next to Save, with a confirmation, so
  the backup password can no longer be dropped by an absent-minded click on Save.

### Improved
- **The Backups button became "Backup manager"** and moved down to the other backup
  buttons in the settings, where you would look for it.
- **Backups window in two columns**: taking a backup, the automatic schedule and
  the password on the left, retention on the right.
- **Backup diagnostics trimmed to the eight figures that matter**: count, total
  size, largest and smallest, the period covered, and the next, newest and oldest
  backup.
- **Usage statistics reduced to twelve figures in three clear rows**, with the
  overview and the per-view breakdown side by side instead of stacked. Numbers that
  only repeated what a chart already showed are gone.
- **A backup password you are still typing survives** changing another setting in
  the same window, it used to be thrown away when the page rebuilt itself.
- **A stored password shows as dots**, so you can see that one is set without it
  ever being readable.
- **The update row got the same two-column shape as the toggles above it**: check
  button and version on the left, the auto-update switch on the right.
- Jumping from a statistics chart into the library raises the library over the
  backups window instead of closing it, so closing the library lands you back on
  the statistics you came from.

### Fixed
- **Fourteen tooltips described the wrong thing** and were rewritten in all 20
  languages, among them the backup button (it never opened a page in the expert
  menu), the duplicate finder (it offers no merge), the usage-statistics switch (it
  shows the dashboard, the copy history does the counting), the variable-defaults
  option (it remembers your last value), the view-tab border, the tile-name and
  preview-length options, and the update-check-at-launch switch (it needs
  auto-update on).
- **"Never used" means never used**: the cleanup list no longer mixes in prompts
  that were merely untouched for a month.
- **Switching smart retention on no longer overwrites the plain keep count**, so
  the number you set is still there when you switch it back off.
- **The clear button in the number fields of the backups window** ("Backups to
  keep", the retention tiers, the top-list length) sat beside the field instead of
  inside it, and disappeared for good once it had been used. It now sits at the
  right edge of the field and comes back as soon as the value does.
- Clearing one of those fields and clicking away lands on the setting's default
  instead of leaving the field empty or dropping to the lowest possible value.

## 2.6.2 (2026-07-26)

Backups get their own window, their own encryption and a lot less disk space. The
expert menu was re-sorted from scratch, the portable version is now a single file,
and a long list of rough edges is gone.

### Added
- **Backups window**: the Backups button in the settings opens a page of its own:
  interval and retention, diagnostics, the restore list and the usage statistics,
  all in one place instead of buried in the expert menu.
- **Encrypted backups**: exported backups are AES-256-GCM encrypted. By default a
  built-in key is used, so a backup still restores on any PC. Set an optional
  **backup password** to protect new backups with a key derived from it; older
  backups keep whatever protected them.
- **Password prompt when restoring**: if a backup file needs a different password
  than the stored one, the app asks for it (with a reveal toggle) and lets you retry
  without picking the file again.
- **Compressed backups**: snapshots and exported files are compressed, which takes
  a backup down to a fraction of its former size. Ten snapshots are kept by default,
  so it adds up. Older, uncompressed backups still restore.
- **Portable start asks about your data**: starting the portable version next to an
  existing installation offers to take those prompts along or to start empty.
  Nothing is moved or deleted either way.
- **Split reset buttons**: "Delete all data" and "Reset settings" are separate
  actions now, so you can clear one without losing the other, optionally with a
  safety backup first.
- **Pause the clipboard watcher from the inbox**: a switch in the inbox window
  starts and stops collecting.
- **New expert options**, all off by default: monospace editor, dim the toolbar
  until hovered, hide the window after copying, skip duplicate entries in the copy
  history, back up before a reset, and keep the buttons of switched-off features in
  the toolbar.
- **50 % option** for UI and icon size, for very high-resolution screens.

### Improved
- **The portable version is a single file.** The PDF preview library is built into
  the exe, so nothing has to travel next to it any more.
- **The installer runs through in one pass**: choosing "for all users" no longer
  makes it restart itself halfway through. It asks for permission once at the start.
  A portable installation now lands in its own folder next to the setup file.
- **Expert menu re-sorted**: the oversized "Tiles" block is split into *Tiles &
  copying*, *Tooltips* and *Tile appearance*; copy-history options sit with the copy
  history; folder settings sit with the feature they belong to. 77 settings whose
  name alone does not explain them now have a tooltip, in all 20 languages.
- **Richer backup diagnostics and statistics**: backups this week, the period the
  kept backups cover, copies per day, the most-used prompt, the share of prompts
  ever used and the average prompt length.
- **Tiles lift slightly on hover** by default, and update checks at launch are on
  by default (both switchable).
- Restoring a backup no longer reloads the window; it confirms which file was
  imported and how many prompts came back, or shows why it failed.
- Settings screen: shorter, without redundant sub-headings. The update row holds
  auto-update, the check button, the version and the Backups button in one line.
- Tool icons in the toolbar menu match the real buttons, expert dropdowns are
  themed with their label on the left, and the backup page remembers which sections
  were expanded.

### Fixed
- The version history in the editor is fully reachable on small windows, and only
  as tall as its contents.
- No more flicker when changing a setting, taking a backup, or collapsing a
  category in the expert menu.
- "Reset settings" kept the backup password instead of discarding it, losing it
  would have made every password-protected backup unreadable.
- Copying a prompt with variables follows the same rule as every other prompt now:
  a plain click copies, a fast second click or Enter also pastes. Double-clicking
  such a prompt works again.
- The backup password field shows one reveal icon instead of two, and is saved with
  its own button instead of whenever the field lost focus.
- Minimize, maximize, close and the settings button no longer show tooltips, and
  close no longer turns red on hover.
- Tiles keep their press animation while the pointer is over them.
- Folder settings in the expert menu follow their feature switch, and scrollbars
  keep an even margin in the remaining dialogs.

## 2.5.0 (2026-07-11)

A big feature release: a custom window frame, smarter search and sorting, batch
editing, version history, backups, statistics, a duplicate finder, auto-paste and
a clipboard inbox, plus finer tooltip control. Everything new has an on/off switch
in the expert menu, in all 20 languages.

### Added
- **Custom title bar**: the native Windows frame is gone; minimize, maximize and
  close now live in the app's own top-right corner and follow every theme.
- **Automatic backups & restore**: rotating snapshots of your whole store, taken
  on start and on demand, with settings, diagnostics and a restore list all on the
  expert **Backups** page. Optional period-based (day/week/month) retention.
- **Version history**: every prompt keeps a history of its previous name/text;
  open the collapsible **History** row in the editor to preview and restore.
- **Batch operations**: a **Select** mode in the library: multi-select (with
  Shift-range) to set color, (un)favorite, add/remove from a view, export or
  delete many prompts at once.
- **Usage statistics**: a dashboard on the expert **Backups** page with copy
  totals, most-used bars, cleanup candidates and per-view counts.
- **Duplicate finder**: find near-duplicate prompts (expert · Tools), compare
  side by side, keep one, or mark a pair as "not a duplicate".
- **Fuzzy library search**: typo-tolerant search ("promt" still finds "prompt").
- **Smart sort**: sort the library by **Most used** or **Recently used**.
- **Auto-paste**: a fast double-click (or Enter) on a tile, library row or pill
  copies **and** pastes into the last app you used (opt-in).
- **Clipboard inbox**: an optional watcher (normal settings toggle; capture
  length + inbox size in the expert menu) that collects text you copy anywhere,
  so you can save the good bits as prompts.
- **Live length counter**: chars · words · ~tokens under the editor textarea.

### Improved
- **Tooltips** now wait for an adjustable hover delay before appearing, so moving
  the mouse across the window no longer flashes every hint. A plain **Show
  tooltips** switch was added to the normal settings, above the screenshot toggle.
  Setting tooltips that point to expert options now break onto a tidy second line.
- **Click the app logo** to open the project's GitHub page; **click the version**
  next to *Check for updates* to open the releases page. After a check the version
  line reads the result ("Latest version already installed" / "Update to X available").
- **Settings** popup is wider and tidier: theme / language / font / text size / UI
  size / icon size sit three across; the on/off toggles fill two columns; full-width
  field labels moved to the left of their control. The per-page views editor is gone
  (views are managed from the top view tabs, the "+" adds one, right-click a tab to
  rename, resize its grid via dropdowns, recolor or delete); the **Favorites view**
  toggle moved into the toggle grid.
- **Right-click the top toolbar** to toggle *every* top-bar button, library, copy
  history, chain, pin, clipboard inbox, favorites, view tabs, quick grid, logo, title
  (everything except Settings). Each entry shows its own icon, and the menu scrolls if
  the window is too short.
- **Image tiles** now fill the whole button edge-to-edge and stay put while the
  window is resized.
- **Batch operations** are faster, the backend no longer echoes every prompt back
  over the bridge after a bulk change; the library search no longer re-scores every
  prompt three times per keystroke.
- Prompts with **variables** always ask for them before copy + auto-paste.
- **Icon size** now also scales the bottom prompt field, the Save button and the top
  view tabs and grid-size boxes, so the toolbars stay balanced instead of the icons
  dwarfing what sits beside them.
- **Settings** layout refinements: text size sits under font in the third column, the
  global hotkey is its own row under the toggles, "Updates" is a left-aligned heading,
  and the expert menu keeps a compact two-column width.
- **Updating / reinstalling** removes the previous version automatically and silently,
  no leftover uninstaller window, and your prompts and settings in AppData are kept.
- **Expert menu** reorganised: the scattered "Extras" groups are dissolved into their
  proper categories, every default-off feature is tagged **(Standard aus)**, and new
  sliders were added (grid padding, popup corner radius, backdrop dimming).
- **Statistics** show more: views, media prompts and variable prompts; the backups page
  gained largest/smallest-backup diagnostics, a tidier settings row, and an always-on
  auto-backup with "Backup now" beside the interval.
- **Screenshot dialog** always fits without scrolling (the preview scales down), and the
  save-to-folder toggle sits inline at the bottom.

### Fixed
- **Copy history no longer empties itself.** The retention window defaulted to 7 days,
  which silently deleted entries for anyone who copied less than weekly. It now **keeps
  forever** by default (bounded only by the entry count), with an "∞ forever" option
  plus 7 / 30 / 90 / 365-day choices in the expert menu.
- **UI size** scaling no longer breaks the layout, it uses the WebView's native zoom,
  which keeps popups, the grid and hit-testing aligned at every scale.
- The **clipboard inbox** icon shows a numbered badge whenever collected items are
  waiting, instead of clearing the count the first time you open it.
- The **Updates** line returns to showing the version number after you close settings,
  so a transient "already newest" message doesn't linger.
- The **view editor** dialog's close ✕ matches the other modals (and is a bit larger),
  and the title-bar **★** favorites toggle is a touch larger.
- The **settings popup** sizes to its content and centres, no empty band at the bottom
  on a large window, while still capping at the window height and scrolling inside.
- **Delete all prompts** and **Expert menu** reliably share one row (delete left, expert
  right); a later CSS rule had been stacking them.
- Keyboard focus now shows a **themed focus ring** on every button and chip instead of the
  WebView's off-theme blue outline.
- The **"Favorites only"** filter chip keeps its gold highlight and the **"Clear history"**
  button shows its red styling again (two more CSS cascade fixes).
- **Escape** now closes the copy-history panel too, and closing the variable-fill dialog no
  longer also closes the library behind it.

### Security & reliability
- The **updater** verifies the download is a real Windows executable before running it.
- A **failed save** (e.g. disk full, where both the database and JSON fallback fail) is now
  written to the crash log instead of being lost silently.
- **Screenshot deletion** is constrained to the screenshot folder, a matching file name can
  no longer point it at another location.
- **Signed-strength update check**: the auto-updater now verifies the downloaded installer's
  **SHA-256** against the hash published with each release before running it.
- **Update download** URL is now strictly pinned to the exact release path (rejects
  `..`, `\`, encoded traversal, wrong host or non-`.exe`) and refuses a truncated file.
- **Never lose prompts**: rows that fail to decrypt (e.g. after a Windows profile move
  or password reset) no longer get wiped by the next save, prompt writes are locked
  and the raw store is copied to `data.db.locked.bak` instead.
- **Clipboard inbox** honours the password-manager opt-out format, so copied secrets
  are not captured; its watcher can no longer deadlock the app when toggled quickly.
- Hardened `import all` (malformed backups can't crash the app), the "move data
  folder" cleanup (only ever deletes the folder just moved away from), the asset
  scope (store files are denied), and removed an unused window-creation permission.

## 2.4.1 (2026-07-11)

### Improved
- The **update notification** is now a clearer, more prominent card, an icon,
  the new version, and a one-click **Install now** button, while still matching
  your chosen theme.

### Fixed
- The scrollbar in the update changelog now looks exactly like every other
  scrollbar in the app.

## 2.4.0 (2026-07-11)

A polish release: a full-screen viewer for your images and videos, cleaner
tooltips, faster and better-named screenshots, and a tidier expert menu.

### Added
- **Full-screen media viewer**: click any preview image or video in an edit or
  library dialog to open it full-screen. Scroll to zoom in (up to 8×), drag to
  pan around, and close it with the **✕** in the corner or the Escape key.
- **Favorite star in the title bar**: the edit and add dialogs now show a gold
  **★** in their title bar, one click marks a prompt as a favorite, replacing
  the old checkbox row.
- **Forget recent searches**: each entry in the recent-searches dropdown now has
  its own **✕** to remove it from the list.
- **Tooltip toggle**: a new expert-menu option turns the small icon tooltips off
  if you prefer a quieter interface.

### Improved
- **Redesigned tooltips**: every hover hint now uses the same themed popup, and a
  tooltip that is left open hides itself automatically after a short while.
- **Better screenshot names**: captures are now saved as `Screenshot` plus an
  exact date and time; capturing a single window also adds that app's name.
- **Tidier expert menu**: the settings that adjust a feature now sit directly
  under that feature's on/off switch and disappear when it is turned off, so
  there are no more stray sliders for a disabled feature. The optional "extras"
  groups start collapsed.
- **The recent-searches dropdown no longer pops up on its own** when you open the
  library or history, it appears only when you click the search field again.
- **Consistent look**: the three-dot menu on every tile now matches your theme
  regardless of the tile's color or content, scrollbars sit flush against the
  edge, the close **✕** is in the same spot in every popup, and the grid-size
  **✕** is crisp and centered. A clearer chain-link icon marks chained prompts.
- The app title can no longer be accidentally selected as text.

### Fixed
- **Saving a large screenshot as a button no longer freezes the app**: captures
  are stored efficiently and appear instantly.

## 2.2.0 (2026-06-20)

A big update: a built-in screenshot tool, a searchable prompt library, prompt
variables, a copy history, a much larger expert menu, and smoother, sharper
floating buttons.

### Added
- **Screenshot tool**: a camera button captures a screen region or a whole
  window, even protected ones like the Task Manager, and turns it straight
  into a copy button. The capture overlay opens instantly.
- **Searchable prompt library**: the header list is now a search box over all
  your prompts, type to filter, copy with one click, edit with the pencil
  icon, and optionally close the library right after copying. Filter by color
  or type.
- **Prompt variables**: write `{{Name}}` placeholders in a prompt and you're
  asked to fill them in when you copy it.
- **Copy history**: a journal of recently copied and most-used prompts with
  optional timestamps and an adjustable retention time, and it can be turned
  off completely for privacy.
- **Drag & drop**: drop a file, image or text onto the window to create a
  button right away.
- **Expert menu, reorganised and expanded**: tidy tabs (Features / Appearance /
  Privacy / Media) with size scaling for the UI, popups, icons and buttons,
  options to hide the logo or the title, the **"Copied!" text size and font**,
  **floating-button opacity**, history settings, and a guarded reset.
- **Auto-fit "Copied!" text**: the confirmation text scales to the button or
  floating pill (or pick a fixed size and font).

### Improved
- The screenshot overlay now opens **instantly** instead of taking a few
  seconds.
- Floating text buttons resize **smoothly** and always keep their text fully
  visible, they never collapse into a circle and never clip; text and button
  scale up together to the screen size.
- You can drag a floating button only on the visible pill, not on the
  invisible area around its rounded corners.
- All 20 languages are fully translated, including every new menu and option.

### Fixed
- Right-clicking a floating button no longer changes its size.
- Screenshot capture works for windows that previously came out blank.
- The update check no longer mis-orders version numbers.
- Various small layout and resize glitches on the floating buttons.

## 1.8.0 (2026-06-07)

### Added
- **Video player on floating buttons**: hover the lower edge of a video pill
  for play/pause, scrubber, time, loop toggle and sound, same controls as on
  grid tiles
- **Volume slider**: hovering the sound button opens a vertical slider
  (grid tiles and floating buttons)
- **Saved player state**: volume, mute and the loop / play-once choice are
  remembered per prompt and restored on the next start
- **Close button** (X) in the floating button's right-click menu
- The WebView2 setup dialog on first start now speaks all 20 languages

### Improved
- Images and videos fill the floating button **exactly**: every pixel
  visible, no cropping; S/M/L scales the whole button
- Dragging a video button or a video tile no longer stutters
- Tile text keeps its size when the window moves between monitors with
  different display scaling
- The floating button's right-click menu is more compact
- Screen reader labels follow the chosen language

### Fixed
- The image on a floating button could appear wrong or not at all
- A frozen video on a floating button now recovers by itself
- Saving a prompt shows an error message if it fails instead of failing
  silently

## 1.7.0 (2026-06-06)

### Added
- **Collapsible bars**: subtle arrows hide the top bar and the input bar,
  the grid grows to use the freed space, the choice survives restarts, and
  small floating arrows bring each bar back
- **Grid-size picker**: the size fields open a scrollable dropdown with all
  values; the current one is highlighted and the mouse wheel steps through

### Improved
- Settings: font and text size now have their own labelled dropdowns
- The settings scrollbar stays inside the rounded corners
- The image and hide buttons in the input bar line up with the Save button

## 1.6.3 (2026-06-06)

### Fixed
- The auto-update label in the settings no longer wraps in languages with
  longer wording

## 1.6.2 (2026-06-06)

### Improved
- Upgrading over an existing installation no longer asks about the previous
  version, it is removed automatically (your prompts and settings are kept)

## 1.6.1 (2026-06-06)

### Fixed
- Installing an update via the notification or the settings no longer fails,
  the silent installer now starts reliably and the app restarts itself
- The update check runs right after launch (was: 30 seconds later)
- No more white flash at the window edges while resizing
- "You're up to date" in the settings makes way for the version number
  after a few seconds

## 1.6.0 (2026-06-06)

### Added
- **Auto update toggle** in the settings (on by default), with a tooltip
  explaining the once-a-day check

### Improved
- Updates now install **fully automatically**: silent installer, no clicks,
  the app restarts itself on the new version

## 1.5.0 (2026-06-06)

### Added
- **Automatic updates**: the app checks GitHub once a day for a new release
  and shows a notification with an **Install now** button; you can also check
  and install manually under Settings → Updates
- Current version is shown in the settings

### Fixed
- Tile text can no longer overflow its button when resizing the window right
  after startup, sizes are re-validated and tiles clip as a hard guarantee

## 1.4.0 (2026-06-06)

### Added
- **Image prompts**: the image button next to the input saves a picture from
  the clipboard (or via file dialog), clicking the tile copies the image,
  ready to paste anywhere
- **Icon images**: any text prompt can show a picture on its tile instead of
  the name (the click still copies the text)
- Tiles and floating buttons display images edge to edge; the chosen color
  frames grid tiles, floating image buttons are borderless square boxes with
  much larger S / M / L sizes
- High-quality scaling (up to 1024 px, Lanczos) keeps images sharp

### Fixed
- The window now appears only after the first fully sized layout, no more
  visible text resizing on startup
- The "Copied!" overlay on floating image buttons matches the visible image

## 1.3.3 - HotFix (2026-06-04)

### Added
- **Prompt library**: new list button in the header shows every saved prompt
  with its full text, click an entry to edit, drag it onto the grid or use
  its add button to place it on the current layout
- **Quick grid size**: columns × rows of the active view directly in the
  header, next to the library button
- **More colors**: full-spectrum palette (12 colors) plus a free color picker
- Delete option inside the edit dialog
- Hovering a prompt button shows the stored text (what gets copied)
  in the tooltip

### Fixed
- Wrong text size right after starting on monitors with display scaling
- Tile text no longer shifts while dragging a prompt, the drag ghost now
  follows the cursor exactly and the picked-up tile keeps its size
- Letters with descenders (g, j, p, y) are no longer cut off at the bottom
  edge of prompt buttons
- Words are no longer cut mid-word: text hyphenates where possible,
  otherwise the font shrinks to fit

### Improved
- The installer now lets you choose between **installing for all users**
  (asks for administrator rights) or **only for the current user**
- Deleting a prompt always asks for a second confirmation
- The overflow tray is gone, unplaced prompts live in the prompt library

## 1.3.2 (2026-06-04)

### Added
- **Installer** (alongside the portable exe): desktop / start menu shortcuts
  and "run after install", all pre-selected, all optional
- **Floating button menu**: right-click a floating pill for size presets
  (S / M / L), editing the prompt, or removing the pill
- Floating pills use the same font and text-size rules as the grid tiles
- The default "Home" view follows the app language in all 10 languages
- Automatic check for the WebView2 runtime with a guided one-click install

### Fixed
- App froze when toggling a floating button, fixed for good
- Floating buttons now appear reliably and spawn at the top-left of the
  primary monitor
- Floating button background is fully transparent (no halo, no box)
- Auto-fit tile text fills the whole button with clean word wrapping,
  never clipped at the sides
- Empty row in the floating button menu removed; "Copied!" feedback is
  smaller and unobtrusive

### Changed
- Default grid size is now 5×4
- "Minimize to background on close" is now off by default
- Windows-only build: all mobile (iOS/Android) leftovers removed

## 1.1.0 (2026-06-04)

- First Tauri release: ~3 MB portable exe
- Prompt grid with free placement, multiple views, per-prompt colors,
  10 languages, import/export, floating quick-copy buttons, tray mode,
  autostart
