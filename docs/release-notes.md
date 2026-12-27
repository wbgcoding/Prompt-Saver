## Unreleased

### Fixed

- **Recording result**: closing the window while a save fails now keeps the recording and the window open.
- **Recording result**: Save, Save as and Copy no longer run on top of each other, and Save is off once the recording is saved.
- **Recording result**: Copy works after Save as, and Save, Copy and Discard work after the save folder was changed.
- **Recording result**: a recording that could not be discarded is reported.
- Video editor: opening a second recording while the busy editor still asks about unsaved edits no longer keeps that recording from opening later.
- Video editor: the key overlay names Home, End, the number pad, Win and more, and shows the characters of your keyboard layout.
- Video editor: a pixelated area is hidden from the very frame it was marked on.
- Video editor: exporting a mostly still screen recording keeps its moving parts smooth.
- **Cleanup after a crash**: half-written copies of a saved recording and of the downloaded ffmpeg are removed at the next start.
- **Export errors**: "No access to this file" or "Not enough space" also on a Windows that is not in English.
- **Finished exports**: a virus scanner or sync app briefly holding the file no longer deletes it; if it cannot be placed at all, it is kept and the error names it.
- **Video editor Stop**: stops the export you just started, not an earlier one that is still running.
- Closing the camera window right after pressing Record no longer leaves an empty file behind or blocks the next take.
- A window hidden on another virtual desktop or suspended by Windows no longer counts as covering the window you take a screenshot of.
- A recording on a slow PC no longer copies pictures the video encoder cannot take, and stops with a message if a picture cannot be handed to it.
- A recording stops with a notice when the screen capture fails, for example after a graphics driver reset, instead of going on with a frozen picture.
- A screen recording starts when the data folder lies on a network share or mapped drive.
- **Window recordings**: no more black strip along the right and bottom edge.
- Help: how a chain ends, how many copy history entries are kept, and what happens to placeholders in an export are described correctly.
- **Resized window recordings**: the notice now says the picture is shown smaller, not that part of it is cut off.
- **Delete all data**: the tooltip and the help say that a safety backup is made first and stays in the backup folder.
- **Refused files**: a file on this PC that cannot be used is no longer reported as lying on another computer.
- **Counts**: messages about a single item no longer read like several.
- **Texts**: wrong or misleading wording about vault renewal, reset, stored media, odd video sizes and saving a video as a tile is corrected.
- **Translations**: Portuguese, Turkish, Polish, Dutch, Chinese, Japanese, Romanian, Spanish, French and Italian wording is fixed.
- **Expert menu**: the confirm button of a category reset no longer says the whole menu is reset.
- **Recording and sleep**: if the PC sleeps during a recording, the time asleep is left out instead of filling memory and freezing the picture.
- **Recording**: if the graphics driver stops delivering pictures, the recording ends with a message instead of going on with a frozen picture.
- **Window recordings**: a black margin that could not be cut off right away is now cut later, also when several recordings wait for your decision.
- **Exporting confidential prompts**: pictures of confidential prompts no longer end up readable in a JSON file.
- **Confidential prompts**: making a prompt confidential no longer deletes its earlier versions when the database is busy at that moment.
- **Screenshot shortcut**: pressing it twice quickly on the first capture no longer ends in an error without a capture.
- **Main window**: its last size and position are no longer lost when Windows signs out or shuts down, and a window hanging a little over a screen edge is no longer moved back to the middle.
- **Floating buttons**: a button whose screen comes back while the app is running now returns to its place by itself, and one whose screen goes away is shown as parked right away.
- **Floating buttons**: no more second copy of a button that nothing can close, and a button removed or hidden while the others are still opening stays away.
- A hotkey another program is holding is no longer deleted: Prompt Saver names it, keeps it and arms it again once it is free. Switching on a feature whose hotkey a tile already uses says so, and a hotkey that blocks an AltGr character such as @ carries a note.
- Changing the graphics card switch or the speech model while a dictation loads frees the card's memory afterwards, quitting asks first while the speech models are being moved, an unplugged microphone or camera no longer loses its place to an identical one, and closing the window while online recognition starts keeps the microphone off.
- A settings import no longer puts a tile moved meanwhile back, a deleted colour theme disappears from every window, and the tray menu follows a theme change during its start.
- A placeholder named `__proto__` is filled like any other, and the comparison view stays closed when the vault locks while it opens.
- **Pasting into Word and other rich editors**: a numbered list with blank lines between its items stays one list, a list that starts at 5 starts at 5, text after a titled code block is no longer swallowed, and `2 * 3 * 4` keeps its asterisks.
- **Resetting the expert menu**: switches the reset keeps, such as a clean-up you turned off, are shown as they are, and a reset that cannot be saved puts everything back.
- **Copying a rotating prompt**: if another program holds the clipboard for a moment, the copy is tried again, and a copy that fails is reported.
- **Key display in recordings**: a key pressed before a pause or a protected field no longer stays on screen for the rest of the video, and keys are kept even if another program stops answering.
- **Archiving, folder colors, new color palettes and quick clicks on a switch**: the grid shows and keeps what you chose, also while a sync is running.
- **Floating button menu**: a right-click right after closing it no longer opens a cut-off menu.
- **Search everything**: a locked confidential prompt is no longer found by the path of its attached file.
- **Expert menu rows**: resetting a switch from the dictation model window moves the row underneath, a feature switched off leaves no empty card, and a search no longer counts a row that is hidden.
- **Expert menu values**: the recording folder size and count, and the default sync folder after a data folder move, are up to date.
- **Refused choice**: with "only changed" on, a retention choice that could not be saved shows the stored value again.
- **Tooltips off**: the settings for the note in the tile tooltip are hidden with them.
- **Imported colour palette**: saved prompt, view and folder colours follow it.
- **Clearing the copy history**: the question no longer says it cannot be undone, since Undo restores it.
- **Pinned searches**: renaming or merging a tag carries the pins along, and a pin whose tag is gone finds nothing instead of listing everything.
- **Batch selection**: the library bar says how many selected prompts are not in the list right now.
- **Batch colour**: a free colour goes to the prompts that were selected when it was picked, also after leaving the selection right away.
- **Copy history thumbnails**: every row of a prompt with a picture or video keeps its thumbnail, not only the last one.
- **Copy history refresh**: an open history shows a copy made by hotkey, floating button, tray or grid right away.
- **Copy history counts**: "Most used" counts the prompts it lists, and a search or filter without hits says so instead of "Nothing copied yet".
- **Media details off**: media is no longer measured, and ffmpeg is no longer offered for it, while the details are switched off.
- **Voice input and saving**: saving or closing the editor waits for the last spoken phrase instead of dropping it.
- **Spoken punctuation**: a comma, bracket, hyphen or line break said on its own no longer leaves a stray blank, and Chinese and Japanese phrases join without blanks.
- **Floating buttons**: a button now takes over changes from folder sync, the command line or an import at once.
- **Tray search**: typing with an input method passes on the whole word, and Escape also cancels the quick search that is still opening.
- **Input methods**: Escape while composing text no longer closes a window or dialog.
- **Introduction**: its hints follow a grid that is drawn again meanwhile.
- **Help search**: a new search starts at the best hits instead of further down the list.
- **Keyboard**: closing the help, language, speech model or update dialog with its X or a click beside it puts the focus back where it was.
- **Screen readers**: floating buttons no longer say "Copied!" when settings change.
- **Command line**: the automation guide now says that a portable copy's command is answered by a running installed copy and works on that library.
- **Command line**: a changing command no longer runs on its own when another Windows account or program holds the app's command channel; it exits with 3 and changes nothing.
- **Second start**: opening the app again while it is still starting slowly no longer ends the first one. The second start waits and then shows the window.
- **Always on top**: when the setting cannot be saved, the switch goes back and the app says so; the command line exits with 3 instead of 0.
- **Command line**: `export`, `import` and `backup list` on a slow or unreachable network drive no longer freeze the running app.
- **Command line**: a refused command without a running app no longer adds an empty line to its error message.
- **Command line**: after `screenshot` or `edit-image` started the app from a terminal, pressing Ctrl+C there or closing the terminal no longer ends the app.
- **Command line**: with only the output or only the error messages redirected to a file, the other one still shows in the terminal.
- **Command line**: two changing commands started at the same time now run one after the other, so neither undoes the other's change.
- **Export**: a typed name such as `prompts.md` no longer replaces an existing `prompts.md.json`. The new file gets a number.
- **Import**: comparing against a library with many pictures needs far less memory.
- **Version history**: when it cannot be read, the editor says so instead of showing no versions.
- **Attached files**: when the copy of an attached file cannot be made, the app now says so instead of saving in silence.
- **JSON import**: a prompt that has only a picture or an attached file is no longer left out.
- **Moving the data folder**: the move is refused while any prompt is still being saved, so no prompt keeps pointing into the old folder.
- **Confidential prompts**: a changed note or caption is no longer dropped while the vault is locked. The app asks for the password or says why it cannot save.
- **Syncing**: a prompt you just archived, deleted, restored or retagged no longer jumps back when changes from another PC arrive at the same moment.
- **Picture tiles**: a view with more than 80 picture tiles no longer loads some of them again on every redraw.
- **Duplicate finder**: comparing three or more prompts now shows all their texts, and its usage count counts each opening once.
- **Views**: duplicating a view now shows the new view even when its grid size cannot be set.
- **Video tiles**: an autoplaying video now goes on after you switch to another view and back.
- **Grid folders**: an open folder now follows changes made from its menu or by sync, instead of showing the old members.
- **Dragging**: Escape now ends the drag of a tile, a grid folder or a library row, instead of the release still moving it.
- **Grid folders**: releasing a member over its own open folder now leaves it inside, instead of moving it to the cell underneath.
- **Grid folders**: dragging a prompt that sits in a folder from the library onto the grid now takes it out and places it, instead of nothing happening.
- **Frame counter and waveform**: the editor's counter names the frame on screen and never passes the last one, and quick zooming no longer leaves a coarse waveform.
- **Play button**: a video that cannot be played no longer leaves the button on "Pause".
- **Typed overlay text**: text or times typed into an overlay field are no longer lost when you drag the overlay on the timeline or on the picture without leaving the field first.
- **Camera picture in the editor**: a camera take that arrives while its recording is still loading is no longer lost.
- **Camera window**: microphone and resolution are locked as soon as Start is clicked, and Pause works only while the take is running, so the clock stays right.
- **Missing video in a restored edit**: total length, export note and preview now leave it out at once.
- **Unfinished edits**: they are offered again after the microphone track is merged into the recording, also when the only change was removing the default size, and "Cancel" at that question keeps them until you edit anew.
- **Overlay over an inserted video**: an overlay starting in a trimmed or cut part no longer shows on the video inserted there in the export.
- **"Small" quality**: a short or uncut recording with a high bit rate is now encoded again, instead of being copied at its full size.
- **Grid size**: after a resize the tiles that still fit stay where they are, following the size you just came from.
- **Failed backup, restore or import**: the job list and the taskbar show it as failed instead of finished.
- **Storage overview**: a screenshot or recording kept as a prompt is counted once, no longer also under attachments.
- **Open folder**: a folder with a comma in its name opens instead of another one.
- **Duplicate search**: groups with the same score keep their order from one scan to the next.
- **Tags**: renaming or deleting a tag no longer fails when the settings cannot be read.
- **Cancelled jobs**: stopping an export, conversion, download or picture text run no longer says it is finished or shows 100 %.
- **Theme editor**: a press beside the dialog, Escape, the close button, another theme in the list or an import now asks before edited colours are dropped.
- **Restoring a backup**: the Restore button shows that it is working while the content of a large copy is checked.
- **Automatic backup**: with no backup yet, the next one shows the current time instead of an empty value.
- **Video tiles**: the length shows before the video is played.
- **Media manager, length filter**: files appear while their lengths are being measured, with a note until then, instead of the window saying nothing matches.
- **Media manager, keyboard**: after Restore or Delete now in the discarded list the focus stays on the list.
- **Media manager, ffmpeg**: once ffmpeg works again, the note about it goes and the missing preview pictures are made.
- **Media manager, large view**: deleting the shown file while the list redraws no longer fails because the view took hold of it again.
- **Media manager, Undo**: after deleting a file whose name was already discarded once, Undo brings back the file just deleted.
- **Media manager, file dates**: a restored picture or recording keeps its original date instead of the time it was deleted.
- **Media manager, held keys**: holding Delete, or Enter on the large view's Delete button, removes one file instead of one after the other.
- **Media manager, large view**: a file that changes and no longer matches the filter stays on show instead of being swapped for a neighbour.
- **Repeating video overlay**: picture and sound now repeat in every pass of an exported video, instead of the picture standing still and the sound ending after the first.
- **Text recognition**: a frame around a single line of text now reads it, instead of answering that no text was found.
- **Language pack notice**: "Later" now brings the notice back after a week, instead of hiding that update for good.
- **Screenshot and color picker**: a minimized window stays minimized afterwards, instead of opening over the program you are working in.
- **Screenshot folder without write access**: the error now appears at once, instead of after a long wait.
- **Save as**: a file name ending in .gif, .tiff or another format the app cannot write is now refused, instead of holding a different format than its name says.
- **Moved Pictures or Videos folder**: screenshots, recordings and the file picker now use the folder Windows names, for example inside OneDrive or on another drive. A default folder that already holds your files stays in use.
- **Failed update**: if an update is not installed, for example because the Windows prompt was declined, the next start says so and links to the download page.
- **Update check without network**: a check that fails, for example right after sign-in, is now repeated shortly after instead of a day later.
- **Video overlay**: a file whose picture begins after its sound no longer shows the picture too early in an exported video.
- **Batch export**: a recording whose sound tracks cannot be read is now counted as failed, instead of being exported with the microphone only.
- **Batch export**: choosing another export folder while a batch runs no longer makes the remaining recordings fail.
- **Batch export as GIF**: the files now have the same size and frame rate limits and the same colors as a GIF exported from the editor, so they are much smaller.
- **Animated picture overlay**: exporting a small animation drawn large needs far less memory.
- **Folder sync, changes from two computers**: a change from another computer is no longer overwritten without a copy when you edit the same prompt at that moment.
- **Folder sync, restored prompts**: a prompt restored from the trash stays restored, also after a restart or while the folder was away, and it arrives on your other computers.
- **Folder sync, after an outage**: changes made while the folder was unreachable are written once it is back, and a file deleted by hand is written again.
- **Folder sync, confidential prompts**: the readable file of a deleted confidential prompt is removed at the next start.
- **Folder sync, switching folders**: an old copy in another folder no longer brings a deleted prompt back from the trash.
- **Folder sync, renamed files**: a file renamed only in upper or lower case no longer turns into a second prompt.
- **Folder sync, note in the folder**: a newly written AGENTS.md also says to leave the delete markers and the folder id file in place.
- **Uninstall**: the data page now names a data folder you moved and the downloaded tools and speech models that stay.
- **Reinstall over a newer version**: removing the old version no longer fails when its install folder is only recorded in quotes.
- **Setup languages**: on Windows in Russian, Korean, Hindi, Indonesian, Vietnamese, Czech, Ukrainian or Swedish the setup is now fully English instead of partly blank.
- **Setup texts**: a running app that the setup may not close is now explained in German, French, Polish and Romanian, the reinstall page has its subtitle again, and German says "du" throughout.
- **Resizing in the video editor**: a box dragged past the picture edge now stops there instead of moving its other side.
- **Dragging in the video editor**: text typed just before a drag is kept, and a box held while another recording opens no longer lands in the new one.
- **Dictation**: a last short word spoken right after a very long sentence is no longer lost.
- **Dictation with your own model file**: if the file disappears just as dictation starts, the message now says that the file is missing.
- **Dictation**: a sentence no longer ends in an error when only the check for a repeated phrase fails.
- **Dictation in Turkish**: an invented closing line written in lower case is now filtered out like the capitalised one.
- **Own speech model files**: a file that was replaced and added again now shows its real size, and the memory check uses it.
- **Text recognition**: after installing the matching language pack in Windows, the automatic language uses it right away instead of only after a restart.
- **Theme**: a window that is still loading no longer goes back to the old theme when the theme is changed at that moment.
- **Language**: after two quick language switches the recording bar, the screenshot overlay and the camera window no longer stay in the earlier language.
- **Full-size picture view**: zooming back to 100 % while still dragging no longer leaves the picture off centre or closes the view.
- **Screen readers**: the list of recent searches is announced in the current language after a language switch.
- **Overlays in the video editor**: the add buttons wait until the recording has loaded, and a replaced file shows its new name at once.
- **Save as after an export**: the button waits for its dialog, and a late answer no longer points "Open file" at the previous recording.
- **Video size presets**: the pressed button stays lit and remembered, so 50 % of a 1440p recording no longer turns into 720p.
- **Video export**: the destination field shows the folder you picked, Stop also skips the disk warning, and switching the fade off locks its step buttons too.

### Changed

- **MIT License**: Prompt Saver is now open source. You may use, change, share and sell it, as long as the license text stays with it.

### Improved

- **Shared backup folder**: two computers or copies of the app that use the same backup folder now each keep to their own schedule and their own number of backups, and the list marks the backups of the other library.
- **Backup folder out of reach**: the settings now say so. Backups made in the data folder meanwhile, and ones a cut-off folder change left behind, move to the chosen folder as soon as it is back.
- **Attachments stay**: the clean-up no longer deletes a file that only a backup in an earlier folder, on a drive that just dropped, or one still being written needs.
- **Restoring a backup**: refused while an export, a conversion or a camera recording runs, instead of cutting it off.
- **Taking over your library**: a message now says if the backups could not be copied along.
- **Tile with a file and a preview picture**: copies the file again after a restart, not its preview.
- **Data folder on a network drive**: the database now uses a mode made for network drives, and a computer that may only read the folder no longer changes it. A banner appears when another computer takes the folder over meanwhile.
- **Vault timeout**: the copy history now drops the text and pictures of confidential prompts as soon as the vault locks.
- **Vault timeout**: an open grid folder holding a confidential prompt, and an enlarged picture of one, now close when the vault locks.
- **GIF from a long recording**: converting is faster, and the colours come only from the 30 seconds the GIF shows.
- **Exports stay**: a video exported into the folder the app captures into, where an edit of a fresh recording lands without an export folder, is no longer removed by the automatic clean-up.
- **Sound keeps recording**: if Windows switches to a sound device that cannot be opened, the recording goes on with the previous one instead of losing that sound.
- **Recordings stay**: the folder the app captures into can no longer be chosen as the recording folder or the video export folder, and recordings already saved there are kept when you change or reset the setting or take over another library.
- **Restoring from the command line**: the answer now says how many unreadable entries were left out, and a backup of which no entry opens is refused.
- **Restoring a backup**: if its content cannot be checked beforehand, the question now says so.
- **Taking over your library**: if the attachment paths cannot be updated, a message now says that the files still lie in the old folder and that you must keep it.
- **Taking over your library**: the window, tray and hotkeys keep responding while large attachments are copied.
- **Data folder**: taking over or moving your library can be tried again after a failure; the attachments the failed try had copied are removed, so they no longer block the next one.
- **Long passwords**: a password over the limit of 128 bytes is now refused with a message that names the limit, instead of "enter a password" or being cut off unnoticed in the backup password fields. A full backup made in demo mode no longer carries the folder path of the sample files.
- **Key display in recordings**: importing settings or restoring a backup can no longer switch it on or widen it to every key, so a file cannot make typed passwords show up in your videos.
- **Media manager**: "Delete forever" no longer damages a recording that is still open, a folder that cannot be reached is reported instead of looking empty, a failed background job now says so, and the file dialog lists every picture and video type that drag and drop takes.
- The backup list folds by month, and an open month starts with its three newest backups, with a button for the rest.
- **A tidier expert menu**: switches for dragging onto views and for the tray search show only where they work, the mouse wheel switch stays without the capture tools, two small groups moved into their neighbors, and picking a color no longer saves on every mouse move.
- **Backups have their own section**: the list moved out of "Troubleshooting" into "Backups", with the number of backups in its title.
- **Accessibility**: color fields stay visible in Windows contrast mode; with large Windows text the speech model dialog fits, the shortcut list stays readable in a small window, and the media manager and video editor no longer cut off buttons; screen readers get a name for every field, and the small x on a tag is easier to hit.
- **Easier to read in every color theme**: text on buttons, links, warnings and the favorite star now stands out clearly from its background, also with your own theme colors.
- **One name per feature**: labels, messages and the help now call each feature by the same word everywhere, for example "Voice input", "Text recognition" and "Color picker".
- **Smooth motion**: menus slide out of their button and back in, dialogs, lists and tabs open, close and move smoothly instead of jumping, the settings gear turns as the settings open, a shown password unrolls across its field, a refused entry shakes once, and the statistics charts draw themselves. The "Animations" setting turns this off.
- **Movement that shows the way**: views and settings pages push each other aside while the window glides to its new size, a tile grows into its editor and goes back to its place, a dropped tile glides from the pointer into its cell, a new color theme fades in, and the tiles rise one after the other when the app starts.
- **Smoother folding**: sections, groups and lists open and close without stutter, and their arrows turn along with them. Rows that depend on another setting, such as "Start in the background" under autostart, unfold and fold up instead of popping in, also under the switches of the expert menu, which no longer redraw the whole page. "Advanced options" in the editor open in one single motion, the editor glides to its new size when you switch "Rotation" on or off, and the About window no longer jumps in width when its license list closes. The quick voice settings of the microphone button fold their rows the same way and stay at that button.
- **More room to read**: the header of the help and the settings shrinks as you scroll and shows how far down the page you are.
- **Dropping files**: a folder opens as you drag a file closer and takes it in.
- **Quick voice settings**: a second right-click on the microphone button closes them again.
- **Tidier windows**: the backup manager puts each button beside its text and shows long explanations as tooltips, and tooltips that only repeated a label are gone.
- **Calmer retention settings**: "Retention" on the backups page is now one table that shows for each kind of data how much it holds, how long it is kept and a button to clean up now. Explanations show as tooltips.
- **Copy history**: the sort field now stands at the end of the filter row, so the list starts one line higher.
- **Search everything**: chips under the field limit the search to one kind, for example only settings.
- **Help and command line guide**: checked line by line against the app and corrected in about 80 places. `settings get` now says when a setting was never changed, and the similarity threshold shows whether or not the hint on saving is on.

### Fixed

- **Recording result**: closing the dialog while the video editor still asks about its unsaved work no longer throws the new recording away.
- **Record button**: a double click on stop no longer opens the choice for a new recording.
- **Next recording**: the sound of the take before stops as soon as the new one is being converted.
- **Camera window**: closing it switches camera and microphone off at once, even while the video editor still has a question open.
- **Background jobs**: a job that ends just as you open the list is no longer shown as running.
- **Prompt editor**: a refused shortcut leaves the one stored before, saving an empty rotation points at the first text, a PDF page that cannot be shown puts the page before back, a page number typed right after replacing the file no longer keeps the old file on show, and what you dictate into the composer is no longer lost when you save from there.
- **Vault timeout**: the chain overview no longer names the placeholders of a locked prompt, and a closed editor keeps no picture of a confidential one in memory.
- **What's new**: the notice waits until the start questions are answered and the window is on screen, so it covers no buttons and is not missed after a start into the tray.
- **Copying with placeholders**: a prompt without a tile in the open view is copied from the library without an error and counts as used, and a tile stays usable while a fill-in window opened by a shortcut is waiting.
- **Hide after copying** now also works for shortcuts of prompts with placeholders.
- **Vault timeout**: the grid no longer keeps confidential text in memory when the timeout had already run out as it was drawn.
- **Vault timeout**: confidential text also leaves the library and the copy history when a change is still being saved as the vault locks.
- **Deleting a view** no longer closes the dialog of another view that you opened while the delete was still running.
- **Favorite star**: a change from folder sync or the command line arriving while you click the star no longer brings back the old star or the old text.
- **Undo in the video editor**: after changing a value a second time, Undo takes back the edits in the order they were made and no longer locks the earlier ones.
- **Copy and tile after closing the editor**: an export left running in the background still copies the file to the clipboard or adds the tile, and the main window says how it went. The draft of the edits is gone then, too, instead of being offered again.
- **Discarded video edits stay discarded**: edits thrown away or already exported no longer come back when the video is opened again.
- **Video editor progress**: an export left running in the background no longer moves the progress bar of the next one.
- **The export matches the preview**: "Save frame" stores the picture you see, a WebP screenshot is always a still image, and text sits where the preview shows it.
- **Exports no longer hang** on some recordings with a single sound channel; converting them and adding the microphone track also comes to an end.
- **Sound and picture stay together** in exported videos, also when one track is shorter or starts later than the other.
- **10-bit and full-color videos**, for example from a phone, now export and convert to a format that common players can show.
- **Pictures on a video**: an animated GIF or APNG keeps playing for as long as it shows, and a phone photo stands upright in the exported video.
- **Saving a recording to another drive**: the original is removed only after the copy is written out, so a power cut or a pulled drive cannot leave you with neither.
- **Copies of a database with unreadable prompts**: a wrong system clock no longer deletes them by age, and the newest one is always kept.
- **Recordings of a prompt that cannot be read**: the start no longer moves such a recording away from its prompt.
- **Recordings in an unsaved prompt**: a crash or power cut while the prompt editor holds a new recording no longer loses it. The next start moves it into your recordings folder.
- **Backups page**: the clean-up table is measured again each time you open it, so it no longer shows old numbers or "nothing to clean" until the next start.
- **Backup settings**: when a change cannot be saved, the field shows the stored value again instead of the new one.
- **Moving the data folder**: a picture attached while the copy still runs comes along to the new folder, unfinished edits in the video editor keep their inserted pictures and clips, and the move waits while a recording is still on its way to another drive.
- **Uninstall**: your own ffmpeg.exe or ffprobe.exe in the install folder is left alone.
- **Folder sync**: a file of your own whose name ends in ".deleted" is no longer removed from the sync folder after 30 days.
- **Voice models folder**: opening the model list no longer deletes unfinished downloads of other programs when the folder is one you also use for other things.
- **Demo mode**: the data folder can no longer be changed while the demo runs, which could leave your own library hidden. Leaving the demo also brings it back if that has already happened.
- **"Delete all data"** now also removes old copies of the library that a restore or an earlier problem had left in the data folder, and the usage counters.
- **A wrong date** on the PC no longer empties the trash: when a start lies more than 30 days after the one before, nothing is removed by age for the next three days, neither from the trash nor from the copy history or the daily counts, and discarded recordings and saved editing steps stay too.
- **Taking over the installed library** now brings its attachments and recordings along, and its shortcuts, tray menu and floating buttons work right away.
- **Finished recordings stay**: a take that is still on its way to another drive, or still waiting for your decision, is no longer lost when you quit or sign out and shows up in the recordings folder at the next start. The same holds after a crash or a power cut while the result window is open, and for a recording attached in an editor you had not saved; a discarded one stays discarded. The automatic cleanup no longer removes a recording that a backup still refers to or that is open in the editor.
- **Unreadable prompts**: if some prompts cannot be read, a banner now says so and leads to the backups, saving and exporting name that reason, and a failed settings write is tried again instead of being lost.
- **Restoring a backup from another Windows account or installation** is now refused with a clear message instead of leaving an empty library; a backup that can be read in part restores the rest and says before how many entries would be missing.
- **Help and tooltips**: the texts on backups, the introduction, the Markdown preview, the statistics, the shortcut display and the copy history now say what really happens, and the expert menu names the switch for the library button in the top bar.
- An error message now shows a warning sign in red instead of the check mark of a success.
- A new screenshot always opens in front, also while a dialog or the picture view is open, and a file that is still loading asks before it replaces that screenshot. The crop view for text recognition no longer shows the tooltip of "Copy and close".
- **Copying a locked confidential prompt** by keyboard shortcut or from the tray now brings the window to the front for the password question, and a vault that locks while you fill in placeholders ends that copy.
- **The vault lock covers more**: the editor and the compare view no longer show confidential text once the vault locks, unsaved edits come back after unlocking, text copied there stays out of the clipboard history, and a typed tag is no longer lost when you mark a prompt confidential.
- **Keyboard shortcuts**: with the prompt shortcuts switched off, their combinations are free for the app's own shortcuts and your prompts still save; holding a combination saves it once, and pressing the quick launcher shortcut twice in a row no longer brings the launcher back after you closed it.
- **Show the introduction again** closes the settings first, so its hints point at controls you can see, and a button that is switched off gets no hint.
- **Dictation ends with its switch**: switching voice input off, or "Rotation" on in the editor, while it listens now closes the microphone, the last sentence still arrives, and sentences about subtitles are no longer dropped.
- A short read error no longer deletes a downloaded speech model, a move of the models to another folder that was cut short can be repeated, and a model that finishes loading too late no longer stays in memory.
- **Grid and library stay current**: deleted prompts leave the grid and the selection count, rotating prompts show their new entry count after a sync, and comparing no longer reports success when the other entry is gone.
- **Grid changes hold**: a tile moved while a sync runs or just before you switch views stays where you put it, renaming a grid folder keeps what was added to it meanwhile, and a folder pressed during a redraw opens at its tile.
- **Color changes show everywhere at once**: floating buttons, folder windows, grid folders and the color row for several selected prompts follow a new color or color theme right away, and the color picker closes when you scroll.
- **One view per prompt stays one**: with "Prompt in multiple views" off, a Ctrl drop on a view tab and "Add to view" in the library now move the prompt, and dissolving a folder on a full grid keeps every prompt in its view.
- **Folder sync**: prompts you delete while the sync is switched off stay deleted when you switch it on again, also after a restart in between or when the folder was not reachable at first. A file you edited in the folder after deleting its prompt is kept as a copy.
- **Reset settings** deletes nothing on the side: longer keep times and larger history and backup limits, counters, the archive day, your own color themes and speech models, statistics, the sync folder and examples you added to all stay.
- **Backups page**: scrolling or a search hit no longer pushes the settings window up and out of view.
- **Renamed backup folders**: the backups page still shows the newest and oldest backup when a folder name carries no date.
- **Closing the settings by dragging a prompt onto the grid** now works like the close button, so a typed but unsaved backup password is cleared.
- **View tabs and view dialog by keyboard**: Escape in a grid size list closes only that list, the focus stays on the tab or folder you came from, Enter switches tabs again after dragging one, and closing the view dialog while it saves keeps its color and grid size.
- **Setup over an installed version**: the old version now stays until you click Install, so cancelling leaves it working, and an update into the same folder keeps your taskbar pin and desktop shortcut.
- **Uninstalling next to a portable copy**: removing the installed version no longer switches off the Windows autostart of a portable Prompt Saver.
- **Menus of floating buttons and folders**, the placeholder form, the quick launcher and the tray menu have a fine outline instead of a shadow that the window edge cut off.
- **Screen recording on a busy or slow PC** no longer fills up the memory: when the video encoder falls behind, pictures are left out instead of piling up, and stopping no longer waits for a long backlog.
- **Sound in screen recordings follows your device**: plugging in a headset or switching the output no longer silences the system sound for the rest of the take, and the microphone follows the Windows default too unless you picked one.
- **Sound stays in step with the picture** in long screen recordings, also after a moment of heavy load or a pause.
- **Screen recording of a window** with the recording area "All screens" or "Current screen": a maximized window is no longer cut off at the left and top, a closed one no longer jumps into the corner, and a minimized one no longer turns the picture black.
- **The recording bar leaves your keyboard alone**: Escape and Space reach the program you are recording instead of stopping or pausing the take, and the bar stays on screen beside a window that hangs over a screen edge.
- **Hiding works again for windows that appeared without taking the focus**: floating buttons stay out of screenshots and recordings, and after recording a screen area the main window returns without being pinned above everything and closes to the tray as before.
- **Your microphone stays chosen**: voice input, screen recording and the camera window find it again by its name when Windows gives it a new number, for example after replugging. While it is unplugged the Windows default stands in, and your choice returns with the device.
- **Offline voice input** still types what you said when the microphone is unplugged in the middle of a sentence.
- **Offline voice input** no longer types a phrase twice when you click or type in the field while its preview is shown, or when a cough or noise follows a sentence.
- **Offline voice input** turns the microphone off at once when you stop while the speech model is still loading, and still types what you said before.
- **Offline voice input** no longer types invented lines such as "Vielen Dank." or subtitle credits when only silence, a cough or a click follows a phrase.
- **Your own files stay**: cleaning up attachments and recordings and deleting the old data folder now remove only files the app made itself. Files you put there, vault backups, and saved recordings in a save folder set to the app's recordings folder are kept.
- **Your own `prompts.json` and `settings.json`**: files of these names that are not from Prompt Saver are no longer imported, renamed, overwritten by a move of the data folder or deleted with the old one. A move stops if the target folder holds a different file.
- **Moving the data folder**: the old folder is only offered for deletion once every backup arrived, a move stops at files another library left in the target folder, and attachments of backups made before the move are still found after a restore.
- **Confidential prompts** in floating buttons and folders now ask for the vault password and copy correctly, and a locked button shows its name with a lock.
- **Confidential prompts** stay out of the Windows clipboard history and cloud clipboard also when copied with filled placeholders, from a rotation or as part of a chain.
- **Confidential prompts**: the compare view asks before it writes confidential text into an ordinary prompt, and the export says that only this vault can read encrypted prompts again.
- **Editor**: clearing the text of a saved prompt no longer stores an empty prompt; the editor stays open and points at the field.
- **Editor**: saving no longer undoes what another window, the command line or folder sync changed while the editor was open. Only your own changes are stored, and if the same text was changed in both places the app asks which one to keep.
- **Screen recording**: logging off or shutting down Windows while a recording is being split into a new part now saves the take.
- **Screen recording**: picking a region or a screen after "Switch" now says that only a window can be picked, and another capture started while you are picking no longer makes the switch do nothing.
- **Camera recording**: a camera or microphone that is disconnected during a take is reported, and what was recorded up to then is saved. A recording folder changed in the settings shows in the open camera window.
- **Keyboard and screen readers**: the focus is kept after a file is dropped onto an open editor and after "More colours" or a custom colour, and a few controls keep their name after the pointer has passed over them.
- **Placeholders**: the same name is asked once, even when it is written with and without a default.
- **Shortcuts, "Rotate on paste" and compare**: setting a shortcut or switching rotation no longer undoes changes made elsewhere. "Use left" and "Use right" reload a side that was changed meanwhile instead of writing over it.
- **Library**: saving a prompt in the editor keeps your place in the list instead of jumping back to the top.
- **"From the start"**: closing the editor right after pressing it no longer shows an error.
- **Command line**: `settings set` refuses settings it cannot change instead of reporting success, and `export --ids` says so when a named prompt is confidential.
- **TXT export**: an image caption with a line break no longer spills into the prompt text on import.
- **Confidential prompts**: a changed lock time also applies to a vault that is already open, and plain text copies left in the sync folder go to the recycle bin.
- **Confidential prompts**: floating buttons and folder windows that are already open drop the text as soon as a prompt turns confidential, so it can no longer be dragged into another program.
- **Recordings**: the automatic cleanup no longer deletes recordings while the database or settings cannot be read, and a custom retention deletes nothing before a number is entered.
- **Backups of damaged data**: while the settings or prompts cannot be read, no automatic backup is made, and a backup you ask for removes no older one.
- **Backups after a clock change**: when the computer clock was set back, a new backup no longer pushes out the one before it, and the backup just made always stays.
- **Attachments that a backup needs** are no longer cleaned up while the chosen backup folder is unavailable, or when the backup stayed in the default folder after you chose another one.
- **Undoing a deleted view** also brings back its folders with their names, colors and contents.
- **Moving or removing a prompt from a view** also works when it lies in a folder.
- **Floating buttons** keep their place when windows are minimized, a screen is disconnected or settings are saved right after a move, and editing states of files on an unplugged drive are kept.
- **A narrow floating button at a screen edge** stays in its place after its right-click menu, also with several screens.
- **Floating folders and buttons with several screens**: after a screen is unplugged a folder no longer jumps onto it, "Take out" puts the button right below its folder, a move with the arrow keys is remembered, and the marker for a missing screen goes once you have moved the button or folder.
- **Copy sound** of floating buttons and folders plays only when something was copied.
- **Restoring an older version** asks first when the editor holds unsaved changes, and "Advanced options" stays open.
- **Pasting from Word or Excel** into the composer inserts the text instead of a picture of it.
- **Cancelling an update** really stops the download, and the app neither installs it nor closes.
- **Camera recording**: quitting during a take asks first and saves it, and the camera window remembers its microphone.
- **Screen recording**: a picture that changed during a pause is no longer missing right after it.
- **Video editor**: an inserted video longer than the recording no longer lengthens the export.
- **Video editor**: a kept edit now remembers mute and volume, and a change to only those is kept too and asked about before closing.
- **Updates** wait while an editor with your work is open.
- **Camera recording**: the microphone can be chosen on the very first recording, and the settings list the cameras by name once the camera window has been opened.
- **Moving the speech models** shows the right progress while the copies are checked and keeps models you add or remove meanwhile.
- **Managers**: a saved format filter that matches no file no longer leaves the list empty, and deleting the selection includes selected files hidden by a filter.
- **Search** shows an edited prompt correctly right away, and a settings or help result opened from the library is no longer hidden behind it.
- **Copied texts** you removed from the inbox appear there again when you copy them anew.
- **Keyboard shortcuts** can use the number pad keys, separately from the digits above the letters.
- **Keyboard control**: moving entries, ticking views, cancelling a background job and closing dialogs keep the focus where it was.
- **Restoring a backup** while folder sync is on: the restored prompts stay, and the sync folder no longer undoes them. Deleting all data also no longer brings prompts back from the folder.
- **Unsaved work in the editor** is no longer replaced without a question by a new screenshot, and a tag you typed but did not confirm is saved with the prompt.
- **Deleted prompts** leave a running chain and every selection at once.
- **Library search** ignores accents in confidential prompts as well, and the list keeps its place after a delete, an archive or a batch change.
- **Keyboard control**: arrow keys move floating buttons to a neighboring monitor, and copying from a folder with Enter follows the auto-paste setting.
- **Screenshot editor**: a text box you are typing in moves along with a zoom, and an unchanged size no longer drops your annotations.
- **Camera recording** stops at once when it cannot be saved, for example on a full drive.
- **Video editor**: exports work with odd picture sizes, with an apostrophe in a file path and with long recordings that show many pressed keys.
- **Speech models**: a deleted or replaced model leaves the memory, and a Windows dictation that crashes no longer stays busy.
- **Backup, restore and import** are shown under their own names while they run.
- **Import and folder sync** keep double braces such as {{title}} exactly as you typed them.
- **Resetting or importing settings** applies the color theme and language in every open window.
- **Shutting down Windows** during a recording saves it without a long wait.
- **Recording and screenshot manager**: the filters keep their names in a narrow window, and the search field gets a row of its own.
- **Tidier layout**: times in the copy history, buttons in the settings and the name field of a view line up, and the welcome hints no longer break their buttons.
- **Deleting a prompt in another window** no longer overwrites the clipboard while a chain is open.
- **French**: file sizes use one unit everywhere (Ko, Mo, Go).
- **Recording and screenshot manager**: Delete always takes the file you just ticked, a range starts at the file you clicked last, "Undo" also works right after the list reloaded or the section changed, and the filter fields show their arrow again.
- **Updates**: a withdrawn version is no longer offered from leftover notes, and an update you skipped is really remembered or the app says that it could not save it.
- **Camera recording** keeps its picture and records without sound when the microphone cannot be opened, names a camera another program is using, and closes the "opening" notice.
- **Screen recording**: choosing a new target cancels a running countdown, the reason a recording stopped early stays on screen, and closing the result while it is being saved no longer throws it away.
- **Screenshot editor**: the eyedropper takes the pixel you click when zoomed in, a very small crop exports exactly as shown, lines copied at the edge keep their length and direction, Shift and mouse wheel zooms the right way, and canceled drags and text edits leave nothing behind.
- **Color picker** shows the same HSL hue as it copies, and a typed color code counts when you click beside the picker.
- **Video editor** asks about unsaved changes only when something changed, and stays open with a message when your editing state cannot be saved.
- **Video editor**: a recording opened while the editor starts is shown, inserted videos keep their place after cuts and speed changes as well as their proportions, and duplicating keeps to the limit of ten videos.
- **Video editor**: the size estimate follows format and quality, very large scaling keeps the proportions, number fields show the value in use, and a dot in the export name no longer cuts it off.
- **Video editor**: arrow keys and Delete leave the video alone while a color palette is open, hidden overlays cannot be grabbed in the original view, and the waveform, blur preview and timeline zoom stay in step with the recording.
- **Exporting several recordings**: an export that has started finishes even when you open the next one.
- **Confidential prompts**: pictures and captions in the grid, the library, floating buttons and floating folders are hidden as soon as the vault locks again.
- **Confidential prompts**: values typed into their placeholders are no longer remembered, and a chain that holds one asks for the vault password again before it is copied after the vault has locked.
- **Floating buttons and folders**: captions keep their size after a restart and stay readable above a picture, the menu of a small folder stays inside its window, Escape cancels dragging something out, and a copy that fails says why.
- **Prompt editor**: a new tile picture is saved even when you save at once, a late clipboard text no longer replaces an editor you opened meanwhile, and a recovered draft stays until you restore or discard it.
- **Comparing prompts** shows when each was edited, compares with what the editor holds at that moment, and takes an attached file along.
- **Voice input**: the copied text includes a last sentence that arrives late, opening another prompt stops the recording, and its dialogs appear in front of the editor.
- **Voice commands** work with Turkish capital letters and between Chinese and Japanese characters.
- **Keyboard shortcuts** show the characters of your keyboard layout, and accent keys and a plus on a number key can be used.
- **Text preview** keeps single asterisks, underscores and lines starting with dashes as text, and code blocks may have a title or line numbers.
- **Tags**: adding a tag to several prompts keeps the spelling you already use, extra commas are skipped, a slow click on a suggestion counts, and undoing a merge brings the archive mark back.
- **Library and grid**: a star set while a picture is measured stays, a new prompt appears when you switch the view while it loads, a jump from the statistics finds every prompt, and dragging a picture out no longer counts as a click.
- **Search**: Ctrl+K stays closed behind the screenshot editor and the shortcut list, the list closes after you pick a pinned search, and the help search finds only visible words.
- **Settings**: a jump to a setting opens its group, resetting a group covers every change, values and switches show at once what is saved, and saved colors return to their defaults with the rest.
- **Folder sync**: the settings say so when the folder does not accept a restored library, for example because it is full.
- **Backups** made in the same second both show their date.
- **Without animations** the "Copied" message, the hint for a blocked second click and the mark on a setting you jumped to show as well.
- **Windows high contrast** shows the selected tab, tool, size, picture choice and media type, the daily chart and all color samples.
- **Tooltips switched off** also hides the plain hints of Windows, and notices that arrive while the window is hidden wait until you see it.
- **Grid folders** show the pictures of their prompts right after the start.
- **Switching views** twice in a row no longer shows the prompts of the view before.
- **Video editor**: inserted videos with non-square pixels keep their proportions, the timeline fills in as soon as the length is known, and closing cancels a running export only after your editing state is saved.
- **Screenshot editor**: undoing every annotation puts the clean picture back on the clipboard, the dashed frame disappears with its text, and a plain click on the crop box keeps the zoom.
- **Recording and screenshot manager**: the click that brings the window back is no longer lost, a second Delete in the large view cannot keep the file from being removed, and "Delete forever" stays with the section you asked in.
- **Grid**: the keyboard focus stays when a picture arrives or a toolbar menu entry is switched, the favorite star on a tile follows at once, and Escape cancels dragging a prompt out of a folder.
- **Folder sync**: moved tiles, views and folders stay where you put them after a restart.
- **Folder sync**: a change that had not reached the folder yet is no longer replaced by the older file, for example after a restart, after switching the sync off and on again, or when a file's date alone changes.
- **Folder sync** keeps a copy before it replaces a damaged prompt file, or a text in the app that the folder never had, also with history switched off.
- **Folder sync** no longer overwrites newer files with older text after only the prompts or only the settings were restored or imported from a backup.
- **Videos and the data folder**: converting or cropping a recording keeps every audio track and the files that belong to it, the data folder waits until a video is finished before it moves, and the taskbar icon no longer stays red after a failed job.
- **Long GIF exports**: saving a recording or video as a GIF now needs only a fraction of the memory, so longer clips no longer slow down or stall the computer.
- **Tiles stay in the grid**: dropping a prompt onto a taken cell moves the other tile to a free cell instead of removing it, a prompt pulled out of a folder of another view shows there again, and the overflow notice's button brings back every tile that has no cell.
- **Names in the expert menu**: a click on the name of a switch now toggles it. Before, nothing happened or a changed switch jumped back to its default, and a click on the backup interval name reset it.
- **Your own color themes** show in every window, also on floating buttons, folders, the quick launcher, the tray menu and the video editor, without switching "Own themes" off and on first.
- **Theme editor**: dragging a color no longer flickers, and when Windows switches between light and dark while the editor is open, the preview stays and Cancel returns to the new look.
- **Demo mode in German** calls its sample screen recording "Bildschirmaufnahme", like the rest of the app.
- **Dictating with the Markdown preview open**: the microphone in the editor now brings the text field back, so the spoken text arrives instead of being lost.
- **Spoken punctuation**: dictated quote marks, hyphens, slashes and dashes now get the right spaces, so "e hyphen mail" becomes "e-mail".
- **Stalled speech model**: when a model takes too long to load, dictation now reports it at once and can be started again.
- **Offline voice input**: clicking the microphone while the speech model is still loading after app start now finishes that load at normal speed.
- **Search everything**: picking a view now closes the library or the settings, so the view is in front.
- **Search everything** finds settings when you type a capital letter, tells you when ten searches are already pinned, and keeps the keyboard in the search field after pinning or unpinning.
- **Copy history**: the source filter is now as high as the search field and the time filter beside it.
- **Export and import**: a prompt with Windows line breaks is no longer cut off or split when it is read back from a TXT, CSV or Markdown file, and a prompt without a name is kept in a CSV import, also when it holds only a file or a picture. Text and CSV files with old Mac line breaks are read completely.
- **Statistics export**: the copies per day are the same numbers the statistics window shows.
- **Voice input**: the Japanese words コンマ and カンマ type a comma, and the tip for spoken punctuation now names the right Chinese word and says how commands work with Whisper.
- **Translations**: a few messages in several languages now end with their full stop.
- **Readability**: hover, focus and selection stay readable in all themes and in Windows contrast themes: chosen search rows, lists and media tiles with keyboard focus, buttons and field outlines in the small windows, the video editor's zoom buttons.
- **Copy flash**: the flash now also shows on coloured and gradient tiles, and switching it off leaves tiles untouched.
- **Text size**: large Windows text sizes no longer cut code blocks, chart figures, badges and the video timeline; the colour picker's hint no longer overlaps the colour history, and hotkey fields are no longer clipped.

### Changed

- **MIT License**: Prompt Saver is now open source. You may use, change, share and sell it, as long as the license text stays with it.

### Improved

- **Shared backup folder**: two computers or copies of the app that use the same backup folder now each keep to their own schedule and their own number of backups, and the list marks the backups of the other library.
- **Backup folder out of reach**: the settings now say so. Backups made in the data folder meanwhile, and ones a cut-off folder change left behind, move to the chosen folder as soon as it is back.
- **Attachments stay**: the clean-up no longer deletes a file that only a backup in an earlier folder, on a drive that just dropped, or one still being written needs.
- **Restoring a backup**: refused while an export, a conversion or a camera recording runs, instead of cutting it off.
- **Taking over your library**: a message now says if the backups could not be copied along.
- **Tile with a file and a preview picture**: copies the file again after a restart, not its preview.
- **Data folder on a network drive**: the database now uses a mode made for network drives, and a computer that may only read the folder no longer changes it. A banner appears when another computer takes the folder over meanwhile.
- **Vault timeout**: the copy history now drops the text and pictures of confidential prompts as soon as the vault locks.
- **Vault timeout**: an open grid folder holding a confidential prompt, and an enlarged picture of one, now close when the vault locks.
- **GIF from a long recording**: converting is faster, and the colours come only from the 30 seconds the GIF shows.
- **Exports stay**: a video exported into the folder the app captures into, where an edit of a fresh recording lands without an export folder, is no longer removed by the automatic clean-up.
- **Sound keeps recording**: if Windows switches to a sound device that cannot be opened, the recording goes on with the previous one instead of losing that sound.
- **Recordings stay**: the folder the app captures into can no longer be chosen as the recording folder or the video export folder, and recordings already saved there are kept when you change or reset the setting or take over another library.
- **Restoring from the command line**: the answer now says how many unreadable entries were left out, and a backup of which no entry opens is refused.
- **Restoring a backup**: if its content cannot be checked beforehand, the question now says so.
- **Taking over your library**: if the attachment paths cannot be updated, a message now says that the files still lie in the old folder and that you must keep it.
- **Taking over your library**: the window, tray and hotkeys keep responding while large attachments are copied.
- **Data folder**: taking over or moving your library can be tried again after a failure; the attachments the failed try had copied are removed, so they no longer block the next one.
- **Long passwords**: a password over the limit of 128 bytes is now refused with a message that names the limit, instead of "enter a password" or being cut off unnoticed in the backup password fields. A full backup made in demo mode no longer carries the folder path of the sample files.
- **Key display in recordings**: importing settings or restoring a backup can no longer switch it on or widen it to every key, so a file cannot make typed passwords show up in your videos.
- **Media manager**: "Delete forever" no longer damages a recording that is still open, a folder that cannot be reached is reported instead of looking empty, a failed background job now says so, and the file dialog lists every picture and video type that drag and drop takes.
- The backup list folds by month, and an open month starts with its three newest backups, with a button for the rest.
- **A tidier expert menu**: switches for dragging onto views and for the tray search show only where they work, the mouse wheel switch stays without the capture tools, two small groups moved into their neighbors, and picking a color no longer saves on every mouse move.
- **Backups have their own section**: the list moved out of "Troubleshooting" into "Backups", with the number of backups in its title.
- **Accessibility**: color fields stay visible in Windows contrast mode; with large Windows text the speech model dialog fits, the shortcut list stays readable in a small window, and the media manager and video editor no longer cut off buttons; screen readers get a name for every field, and the small x on a tag is easier to hit.
- **Easier to read in every color theme**: text on buttons, links, warnings and the favorite star now stands out clearly from its background, also with your own theme colors.
- **One name per feature**: labels, messages and the help now call each feature by the same word everywhere, for example "Voice input", "Text recognition" and "Color picker".
- **Smooth motion**: menus slide out of their button and back in, dialogs, lists and tabs open, close and move smoothly instead of jumping, the settings gear turns as the settings open, a shown password unrolls across its field, a refused entry shakes once, and the statistics charts draw themselves. The "Animations" setting turns this off.
- **Movement that shows the way**: views and settings pages push each other aside while the window glides to its new size, a tile grows into its editor and goes back to its place, a dropped tile glides from the pointer into its cell, a new color theme fades in, and the tiles rise one after the other when the app starts.
- **Smoother folding**: sections, groups and lists open and close without stutter, and their arrows turn along with them. Rows that depend on another setting, such as "Start in the background" under autostart, unfold and fold up instead of popping in, also under the switches of the expert menu, which no longer redraw the whole page. "Advanced options" in the editor open in one single motion, the editor glides to its new size when you switch "Rotation" on or off, and the About window no longer jumps in width when its license list closes. The quick voice settings of the microphone button fold their rows the same way and stay at that button.
- **More room to read**: the header of the help and the settings shrinks as you scroll and shows how far down the page you are.
- **Dropping files**: a folder opens as you drag a file closer and takes it in.
- **Quick voice settings**: a second right-click on the microphone button closes them again.
- **Tidier windows**: the backup manager puts each button beside its text and shows long explanations as tooltips, and tooltips that only repeated a label are gone.
- **Calmer retention settings**: "Retention" on the backups page is now one table that shows for each kind of data how much it holds, how long it is kept and a button to clean up now. Explanations show as tooltips.
- **Copy history**: the sort field now stands at the end of the filter row, so the list starts one line higher.
- **Search everything**: chips under the field limit the search to one kind, for example only settings.
- **Help and command line guide**: checked line by line against the app and corrected in about 80 places. `settings get` now says when a setting was never changed, and the similarity threshold shows whether or not the hint on saving is on.

## Prompt Saver 4.0.0

Prompt Saver 4.0 brings voice input that works fully offline, one window to manage all your recordings and screenshots, French as a new language, and a library that stays quick with up to 100,000 prompts. A full pass over the code also fixed many faults in saving, backups, recordings, the editors and the installer.

### Before you update

- **Coming from 3.1.0:** this one time, the app does not find the update by itself, because the installer has a new name. Download `Prompt-Saver-Setup-4.0.0.exe` below and run it; your data is kept, and later updates are found automatically again.
- **Coming from 2.x:** install 3.1.0 first, because data from before 3.0 is no longer carried over.
- **Going back:** once 4.0 has opened your data, version 3.1.0 can no longer read it. If you might want to go back, make a backup before you update.

### Downloads

| File | Use it when |
|---|---|
| `Prompt-Saver-Setup-4.0.0.exe` | Installer: choose **all users** or **current user only**; it replaces the previous version and keeps your data |
| `prompt-saver.exe` | Portable version: one file, no installation, keeps its data next to itself |

The `.sha256` and `.sig` files next to the installer let the app check that an update is genuine and complete before it installs. Requires Windows 10 (22H2) or Windows 11, 64-bit, and the Microsoft WebView2 runtime (preinstalled on Windows 11; if it is missing, the app offers Microsoft's installer on first start).

### Added

- **Recordings manager** replaces the old clean-up dialog: preview tiles, sorting, filters, search, a large player view, batch export and delete, and a "Recently discarded" list.
- **Screenshots manager**: the same window lists your saved screenshots, with the app each one was taken of.
- **Offline dictation with Whisper**: voice input can use a local model, so no audio leaves the PC; a manager downloads, switches and deletes models. Larger, more accurate models are available, each named with its exact model and a link to its download page, and the recognition language follows the app or system language. A graphics card can do the work if it has enough memory for the chosen model; it is on by default and falls back to the processor when the card cannot be used. The manager shows disk use, processor, memory and graphics memory with what the chosen model needs, recommends a model that suits the PC including its graphics card, queues several downloads (or all at once), and accepts your own model files.
- **French** as a UI language, including the installer, the tray menu, voice commands and the sample library.
- **Command line**: `prompt-saver screenshot` starts the region selection, and `prompt-saver edit-image <path>` opens an image in the screenshot editor.
- **Quick voice settings** in the right-click menu of the microphone button.
- **Recovery key file** for confidential prompts: save it when you set up the vault to get back in if you forget the password.

### Improved

- **Typed text in the composer** survives a crash or restart.
- **Dictation** stops later (1 minute by default), plays a soft sound when it starts and stops, and shows grey dots typed in the field where the text will land.
- **Screenshot editor**: text follows the tool panel, a clearer crop tool, handles outside the image, and a crop view before reading an image file.
- **Managers**: zoom and pan in the large view, and tidier tiles with date, size and resolution.
- **Usage statistics**: a period choice, more figures (favorites, archived, copies per day) and a chart of the most used tools.
- **Folders in the grid** show their members as small cards with a count badge.
- **Editor**: every missing tag in the quick-add row, a shorter version list, "Save as new entry" from a version, and Save in the discard question.
- **Backup manager** is grouped into Overview, Schedule, Keep backups and Password; the retention section reads in plain words, with steppers and pickers and a one-line summary of what is kept.
- **Composer**: tool buttons stack when the text box grows and come in a new order; dictation is called Voice input everywhere.
- **Capture buttons**: the right-click menu of the screenshot and record buttons starts a screenshot or a recording straight away (and stops a running one). The text recognition button's right-click menu reads a screenshot, an image file or the picture on the clipboard.
- **Attach file**: right-clicking the button opens the file picker when the clipboard holds no file or picture, instead of showing a notice.
- **Rotation** starts switched off on a new installation.
- **Faster** images in the editor, large libraries, the grid, the launcher and the tray.
- **FFmpeg 9.1** is downloaded on first use, after you agree, and checked against a pinned checksum. The installer no longer carries it.
- **Backup folder** can be moved to another drive or a network share.
- **Capture tools** can be switched off; while they are off, nothing of them is loaded.
- **PDF previews** use the renderer built into Windows, which makes the app smaller.
- **Whisper memory**: the speech model stays loaded for a time you choose (60 minutes by default) and can be loaded when the app starts, both in the expert menu under Voice input.
- **Move the speech models**: "Change storage location…" in the Whisper models window moves all model files to another folder or drive, with a check of every copy, and "Restore default" moves them back.
- **Dictation** on a new installation uses Whisper offline; the first click on the microphone opens the model download.
- **Very large libraries** stay quick up to 100,000 prompts: faster start, search, saving and export.
- **Chain copy** puts an empty line between the prompts.
- **Moving a tile** by drag and drop no longer shows an undo message.
- **Fonts** are cut down to six; a font you picked before is replaced by one of them.
- **Theme editor** takes an accent and a background color, and the other colors follow.
- **High-contrast mode** of Windows is followed, and text is never smaller than 12 px.
- **Windows text size** is followed by every window.
- **Dragging a prompt out** into another app starts with Alt held.
- **Passwords** need at least 15 characters.
- **Welcome tour** is three short hints.
- **History** opens with the newest copy first and has a sort menu.
- **Views** that do not fit are in a More menu.
- **Demo mode** starts only with the `--demo` start parameter.
- **Recording control bar** is larger and scales with the screen size and Windows scaling.
- **Recording result**: "Show in Explorer" sits in the button row, so the preview keeps its height, and the video editor is one click away.
- **Video editor** opens where the main window is, its Edit, Overlays and Export tabs are one rounded control, and its help marks every button name and has clearer sketches.
- **Recent searches**: the pin and delete buttons are larger and easier to hit in every search list.
- **Day units** are written out in full everywhere.
- **Faster** saving in large libraries, Markdown folder sync, single edits in the grid, 4K screen recording, and a start that loads voice input only when you use it.
- **Saving** is sturdier: a save that fails is retried a few times, then a banner above the grid tells you the change exists only until you close the app, instead of stray files appearing in the data folder.

### Fixed

- **Starting in the tray** no longer leaves a white rectangle on the screen.
- **Typing with an input method** (Japanese, Chinese, Korean) no longer saves or closes a field when you confirm a word.
- **Backups and restores**: oldest backups go first, a restore after a failed save keeps the right library, restoring only part of a backup keeps the rest of your data intact, and a failed unpack leaves nothing behind.
- **Moving the data folder** refuses unsafe targets and no longer re-imports the old store or loses files when the move fails.
- **Recordings**: microphones with 24-bit or 8-bit audio carry their sound, stopping no longer hangs, and a recording that arrives while another result is open saves the first one.
- **Dictation** failures now say what went wrong, words spoken just before Stop are kept, and a quick restart no longer types a phrase twice.
- **Screenshots of windows** have no black edge, keep the title bar and get transparent corners on Windows 11.
- **Video editor**: keyboard and bar handles, export file names, image overlays and the copy notice behave correctly.
- **Updates and installer**: a standard account no longer installs a second copy, silent installs refuse a downgrade, and a "Just me" install lands in the user's own profile.
- **Hotkeys** with Shift or AltGr fire as recorded, and arrow keys in the grid skip hidden prompts.
- **No more freezes** during password backups, large attachments and recordings, big folder imports and the backup list.
- **Confidential prompts** are no longer saved as a readable draft when you duplicate them.
- **Restoring an older version** shows in the grid even if the editor was closed meanwhile.
- **Unmuting a clip** whose volume slider sat at zero makes it audible again.
- **Backup folder**: other folders that sit inside it are no longer listed or deleted as old backups, and a folder change that cannot be saved keeps the old folder.
- **Sync folder**: a folder change that cannot be saved keeps the old folder and writes nothing to the new one.
- **Recordings manager**: deleting no longer touches a recording that is still running or open in the editor, and the separate sound and keystroke files of a recording move along with it.
- **Imports** recognise prompts already in the library by their cleaned name, and a vault import shows up in search at once.
- **Signing out or shutting down during a recording** finishes and keeps the take, including a pending crop.
- **Text recognition and voice languages** on a German or other non-English Windows show the right message when Windows asks for administrator rights.
- **Backup errors** say whether the file is in use, could not be deleted or its folder could not be opened.
- **Translations** were checked in all twelve languages and many wordings corrected.
- **Many smaller fixes** in the library, the expert menu, the editors, floating buttons, folders, imports and the command line.

### Security

- **Portable mode** lets the windows read only the app's own media folders.
- **Network paths** in folder and file settings are now refused by their text before the app touches them.
- **Attachments** from imported, restored or synced files outside the app's folders are only shown or copied after you pick them again.
- **Confidential prompts** are checked against the vault on every copy path.
- **Turning a prompt confidential** also wipes its old readable text from the library file.
- **Windows tools** such as Explorer and PowerShell start by their full system path.
- **Export and video options** that would write outside the chosen target are refused.
- **Updates** are checked against a digital signature and a checksum before they install.

### Removed

- **Favorites view.** The separate grid of starred prompts, its header star, its Settings switch and its
  column cap in the Expert menu are gone. Stars stay: the tile badge and the library's star filter still
  show favorites, and stored favorites view settings are dropped on the next start.
- **Library tile view.** The library stays a list; the Tiles button and its expert settings are gone.
- **Token estimate** under the editor. Characters and words are still counted.
- **Copy formatted** button. A copy now always carries the plain text and the formatting.
- **Demo mode switch** in the menu. Use the `--demo` start parameter instead.
- **Grouped switch** in the history. The sort menu replaces it.

## Prompt Saver 3.1.0

New in 3.1: tags, custom themes, folders for grid tiles, view tabs and
floating buttons, self-filling and choice placeholders, a markdown preview with
syntax colors, private notes, per-prompt hotkeys, drag-out into other apps, a
tray quick-copy menu, a screen color picker, a standalone quick launcher,
multi-select in the grid, a trash for deleted prompts, placing one prompt in
several views at once, restoring a backup's data and settings separately,
prompts with rotation, a command line, a screenshot editor, offline text
recognition (OCR), voice dictation, screen recording, a video editor,
and a first-run introduction tour.
Almost everything new is an expert-menu switch, most of it off until you turn
it on (text recognition, voice dictation, screen recording, the video editor
and the introduction tour ship on; the screenshot editor is always on).

### Downloads

| File | Use it when |
|---|---|
| `Prompt.Saver_3.1.0_x64-setup.exe` | Installer: choose **all users** or **current user only**; upgrades replace the previous version automatically, your data is kept |
| `prompt-saver.exe` | Portable standalone version: one file, no installation, keeps its data next to itself |

Requires the Microsoft WebView2 runtime (preinstalled on Windows 11 and current Windows 10). If it is missing, the app offers the official Microsoft installer on first start.

### Getting started

- **Introduction tour**: a four-step walkthrough on first launch: what the app does and that your prompts stay on this computer, saving and using a tile, organizing tiles and views, the library and search. It changes no setting. Reopen it any time from Settings; ships on.

### Organize

- **Tags**: label prompts with free-form, colored tags. Type-ahead chips in the editor, a multi-select filter row in the library that matches all or any of the picked tags and stacks with the search, and a manager to rename, recolor or delete a tag everywhere at once.
- **View groups**: drag one view tab onto another and they become a folder tab with a popover listing its views. Rename, recolor or dissolve it from its context menu; Ctrl+Tab cycles through views in visual order.
- **Private notes**: a collapsible notes row per prompt for context you keep but never copy. Shown dimmed in the tile tooltip, found by the search, never on the clipboard.
- **Multi-select in the grid**: point at a tile to reveal a checkbox; a toolbar above the grid then recolors, moves to another view, or deletes everything checked at once.
- **Trash**: deleting a prompt moves it to a trash instead of removing it right away. Restore it or delete it forever from the expert menu's Data group, or let it clear itself after a retention period you choose (30 days by default, or never).
- **Prompt in multiple views** (expert menu, off by default): right-click a tile and pick which other views should also show it; editing it in one place updates every view.
- **Quick launcher**: the global hotkey (Ctrl+Alt+P by default) opens a small standalone search window instead of the main library: type to fuzzy-find a prompt, Enter or click copies it instantly.

### Write

- **Self-filling placeholders**: `date`, `time`, `datetime`, `weekday`, `clipboard` and `uuid` fill themselves in on copy with no dialog, formatted in the app language. A prompt that mixes them with your own placeholders only asks for yours.
- **Choice placeholders**: `{?tone|formal, casual, witty}` turns into a dropdown in the copy dialog and remembers your last pick.
- **Markdown preview**: the editor shows the prompt rendered: headings, lists, quotes, emphasis and code blocks. One field, not two: the rendered view stands where the text field was and hands it back the moment you click into it, in the same box at the same size. Code is syntax-colored for JavaScript, TypeScript, Python, HTML, CSS, JSON, SQL, Bash and Rust.
- **Rotating prompts**: a text prompt can hold a list of texts instead of one; each copy serves the next entry, in order or shuffled, with a small badge on the tile showing the position. Entries travel with export/import, backups, Markdown-sync and version history, and the search finds a match inside any of them. An eligible entry can also auto-advance on every real paste instead of only on copy.
- The fill-in dialog gets a "Clear all" button, and saving a prompt with an empty `{?}` placeholder now warns first instead of leaving it stuck in the copied text.
- **One short placeholder spelling**: `{?Name}`, `{?Name=default}`, `{?Name|A, B}` and `{?@date}`. Prompts, history, trash and imports with the old `{#{…}#}` spelling are converted automatically.

### Copy from anywhere

- **Per-prompt hotkeys**: give a prompt its own global key combination that copies it from any app, even with Prompt Saver in the tray, and optionally pastes it straight away.
- **Tray quick menu**: the tray menu can list your recent and favorite prompts; one click copies without opening the window. It draws as a rounded, themed window in the Windows 11 style instead of the plain system popup; an expert-menu switch falls back to the plain menu.
- **Drag-out**: hold Ctrl and drag a tile, library row or floating button into another app to drop its text there.
- **Floating-button folders**: drag one floating button onto another and they merge into a folder showing up to four previews and a count. Click to open it in place, drag a member out to free it, and it dissolves when one is left.

### Capture and read

- **Screenshot editor**: every capture opens for editing before it reaches a tile, the clipboard or a folder: crop, pen, marker, a highlighter-style blend, line, arrow, rectangle, ellipse, text, a self-numbering step marker, pixelation, a spotlight that dims everything outside a chosen area, resize (the image's actual pixel size, with width/height/percent fields and presets), and a hand tool to pan around while zoomed in (also Space or the middle mouse button) for precise work on a large capture. The crop tool shows a resize cursor at each handle and a move cursor inside the current selection. Full undo/redo, an eyedropper, live width×height while dragging, snapping to the image edges and center. The editor is the only view after a capture, and every edit reaches the clipboard on its own a moment later without filling the Windows clipboard history. Its bottom bar offers Save as, Save as button and New screenshot, and Close, Esc or Enter keep the result. Always on.
- **Text recognition (OCR)**: pull editable text out of a screenshot or an image file, fully offline through Windows' own recognizer. The composer button grabs a new screenshot on a click and reads an image file on a right-click. The result opens ready to copy or save as a new prompt, with small text enlarged first so it reads reliably. Missing a language pack? A "Manage languages" dialog lists everything Windows can recognize with the download size shown up front, walks through Windows' own installer, and can keep installed packs current automatically. Ships on; the button hides itself if Windows has no recognizer at all.
- **Voice dictation**: a microphone button beside the composer and in the editor turns speech into text through Microsoft's online speech recognition, which receives your audio while you dictate and only runs after you agree. Spoken punctuation and commands ("comma", "new line", "delete that") are applied as you talk, in the app language, and a global hotkey dictates straight into whichever field is waiting. Language packs are managed from the same dialog as OCR's. Ships on; the button hides itself if Windows has no speech engine at all.
- **Screen recording**: a record button next to the screenshot button opens the same overlay to pick a window, a dragged region, or the whole screen, with an optional countdown before capture starts. A small floating control bar (elapsed time, live file size, Pause/Resume, Stop, Discard) follows a moved window and stays out of its own recording; two optional global hotkeys and the tray menu can stop or pause/resume it too, live only while it is actually running. System audio and microphone audio both record on by default as separate tracks; the microphone track is captured but not mixed in audibly until you bring it in yourself from the video editor below (switchable off in the expert menu if you would rather it never record); an unplugged microphone just marks its track as lost instead of stopping anything. Stopping brings the main window forward with the result: Save, Save as…, Copy, Discard, or a Video editor button; Save/Copy share one recording folder. Recording always writes MP4; three quality steps and an optional WebM, AVI, MOV, MKV, animated WebP or APNG format convert it afterward through ffmpeg (offered as a download when missing); GIF, WebP and APNG are capped at 30 seconds and carry no audio, always falling back to the untouched original on a failed or canceled conversion. A recording that never reached its own stop path is removed automatically after a grace period.
- **Video editor**: opens from a recording's result dialog or any video prompt's right-click menu: trim, crop, speed, fades, resize (width/height/percent fields, an aspect-ratio lock, and presets from 4K down to 25%, following the crop without distortion) and image/freeze-frame/text/pixelate/spotlight overlays on a zoomable filmstrip-and-waveform timeline, with a live preview and no processing until export. The preview itself zooms with the scroll wheel (up to 8×) and pans by dragging, for placing a small overlay precisely on a large recording. A few export presets (unchanged quality, smaller for chat, GIF) remember your last choice. Click an overlay in the preview to select it. A trim-only export keeps your microphone voice, Export has its own tab, and the editor works with keyboard and screen reader. Export format also covers AVI, MOV, MKV, animated WebP and APNG besides MP4, WebM and GIF, each with a short note on what it's for; GIF, WebP and APNG never carry audio and warn once a clip runs long, since all three grow large fast.

### Also in this release

- **Command line**: `prompt-saver.exe <command> ...` lists, copies, adds, edits, deletes and searches prompts, manages tags and views, exports, imports and backs up, and reads or writes a setting, talking to the running app when there is one. `--json` gives machine-readable output, anything that changes data needs `--yes`, and `prompt-saver.exe --help` lists every command.
- **Signed updates**: the updater installs only an installer signed by the publisher and rejects anything else, even if the download page was tampered with. The downloaded installer is locked against changes until it runs, and the update starts reliably whatever characters your Windows user name contains.
- **Privacy page**: `PRIVACY.md` in the repository lists every case in which the app goes online and how to avoid it; About links to it.
- **Fill-in window fits its form**: the window that asks for placeholder values is fully opaque, only as wide as its fields need, and grows while a choice list is open.
- **Confidential prompts stay out of Win+V**: copying one keeps it out of the Windows clipboard history and the cloud clipboard.
- **Each window only does its own job**: a side window such as the floating buttons can no longer delete data or move the data folder.
- **Moving the data folder takes attachments and recordings along** and offers to clean up the old folder, naming what gets deleted.
- **Grid folders**: drop one tile onto another and both move into a folder in that cell; drag one out and it goes back to the layout.
- **Restore data and settings separately**: restoring a backup, or importing a `.psb`/`.json` backup file, now offers two checkboxes instead of an all-or-nothing swap: bring back your prompts without touching your current setup, or the other way around.
- **Markdown folder sync** (expert menu, off by default, beta): mirrors every prompt as its own readable `.md` file in a folder you pick, kept in sync both ways. The files are plain text (the database is not), so keep anything sensitive out of a folder other people or services can read. Switching to a different folder asks what should happen to the old one, and a delete there only ever removes the files the app wrote itself.
- **Honest credits**: the third-party list shows only what really ships, one row per name with all its versions, and the FFmpeg license text comes with the installer.
- **Interface language** auto-detect follows the Windows display language.
- Smaller touches in the main window: the tag filter popup fits its tags, the bottom bar hides from the top bar's right-click menu, tiles and favorites can always be dragged, the settings dialog is compact, and the undo message stays while you drag the window.
- **An About dialog** and **a real help search** that matches several words in any order and highlights what it found.
- **Allow multiple instances** (expert menu, off by default): run the app more than once at the same time, e.g. against two different data folders. Off keeps the familiar single-instance behavior. Takes a restart to apply.
- The backups window can open its snapshot folder in Explorer directly.
- **Taskbar progress and a remaining-time estimate**: a long export, recording
  conversion, ffmpeg download, backup or import fills the app's Windows
  taskbar icon with its progress, and its progress bar shows a plain "about X
  left" once enough has run for the guess to mean something. Both switchable
  off in the expert menu.
- **Plain-language ffmpeg errors**: a failed video export or recording
  conversion now names the actual reason (file incomplete, no space left, no
  access, and so on) instead of a raw ffmpeg log line. The log line itself
  stays reachable underneath in a closed "Technical details" row with a copy
  button; a cancel was never shown as a failure to begin with.
- Dragging a button, tab or tile onto another shows what would happen: the target dims behind a folder mark in the accent color, the same gesture in all three places.
- Dropdowns and menus flip above their anchor when there is no room below, and never open past the edge of the window.
- The copy history reads like the library: same rows, tags, a type chip and a quiet timestamp.
- The favorites section of the tray menu is on out of the box.
- The privacy switch that keeps the window out of screenshots is now called **Allow screenshots of Prompt Saver** and reads from your side. It ships off, so the window is still left out of screen captures, but if your screenshots come out empty, the switch that explains it is under privacy in the expert menu.
- A backup is either whole or absent: a failed one leaves nothing behind.
- **You are told when your data cannot be encrypted.** Windows seals the database with per-account encryption; on the rare machine where it refuses (almost always a damaged user profile), saving keeps working in readable form rather than losing anything, and you now hear about it: once at startup and permanently under privacy in the expert menu, with no switch to silence it. The next save that succeeds seals everything again by itself.
- "Duplicate" on a prompt now opens the create dialog prefilled with everything from the original, instead of a silent copy: change something first, or cancel and leave nothing behind.

### Make it yours

- **Custom themes**: build your own on top of any of the 16 built-ins: a color input per themable value, grouped and previewed live, saved into the theme dropdown. The floating buttons follow along.
- **Color picker**: a pipette beside the screenshot button freezes the screen and shows a magnified pixel grid with a live readout. Click to copy the color as hex, rgb or hsl; nothing is ever saved.

The complete list is in the [changelog](../../blob/main/CHANGELOG.md).
