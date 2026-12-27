// In-app help articles, English. Assembled with the other language in ui/help.js.

export const HELP_EN = [
  {
    id: "quickstart",
    section: "basics",
    title: "Quick start",
    whatItIs: "Save a prompt as a tile, click the tile to copy it, paste it anywhere.",
    howTo: [
      "Type or paste text into the box at the bottom, press Ctrl+Enter (or Save) and give it a name: it becomes a tile.",
      "Click a tile to copy its text, then paste it into any app.",
      "Right-click a tile to rename it, change its color or delete it.",
      "Drag a tile to move it; drop it on a view tab at the top to file it there.",
      "The library button {icon:library} opens the library: search and filter every prompt.",
      "The gear button opens the settings; everything optional lives in the expert menu.",
    ],
    whatHappens:
      "Three sample tiles are there on first launch (an email with placeholders, an image, a Markdown template); a button above the grid removes them. Everything stays on this computer.",
    tip: "Not sure where something is? Search this help, or start from \"I want to…\" below.",
    settings: [],
  },
  {
    id: "goals",
    section: "basics",
    title: "I want to…",
    whatItIs: "Pick a goal to jump to the article that explains it.",
    goals: [
      ["Save my first prompt", "creatingTiles"],
      ["Put changing parts into a prompt", "placeholders"],
      ["Paste a prompt with a hotkey", "hotkeys"],
      ["Go through several prompts in turn", "rotation"],
      ["Find an older prompt", "librarySearch"],
      ["Sort tiles into folders", "folders"],
      ["Take a screenshot and mark it up", "screenshotEditor"],
      ["Record my screen", "screenRecording"],
      ["Write text with voice input", "voiceDictation"],
      ["Read text from an image", "ocr"],
      ["Keep a prompt private", "confidentialTiles"],
      ["Back up my prompts", "backupManager"],
      ["Take my prompts to another PC", "importExport"],
      ["Change colors and look", "appearanceThemes"],
      ["Get a deleted tile back", "trash"],
      ["Solve a problem", "commonQuestions"],
    ],
    settings: [],
  },
  {
    section: "basics",
    title: "Settings",
    whatItIs: "The settings window holds the everyday choices; everything optional lives in the expert menu, opened from the same window.",
    howTo: [
      "Click the gear button in the top bar to open it.",
      "Appearance: theme, language, interface size, tile font and size, all hotkeys and tooltips.",
      "Behavior: always on top, keep running in the background when closed, start with Windows and start in the background.",
      "Data: import, export, the backup manager and the usage statistics.",
      "System: the About window, the update check and automatic updates.",
      "A portable copy always quits when closed instead of going to the background.",
    ],
    whatHappens:
      "Every change applies at once, with no save button. \"Automatic\" as the language follows Windows and falls back to English. \"Reset settings\" puts the settings back to their defaults and keeps the tiles; longer keep times, larger history and backup limits, your own color themes, speech models and the sync folder stay. \"Delete all data\" removes prompts, history and trash and asks first; settings stay. A safety backup is made before, so the library stays in the backup folder until you delete it there.",
    settings: [],
  },
  {
    section: "basics",
    title: "Introduction tour",
    whatItIs: "Three short hints at the real controls (the input box, the first tile and the library button), shown once automatically right after the example tiles are created.",
    howTo: [
      "First launch: opens on its own, right after the example prompts are seeded.",
      "Later: reopen it with the expert menu's \"Show the introduction again\" action.",
      "Next, Enter or → goes on, ← goes back.",
      "ESC or \"Skip\" leaves any time; ESC also shows where to reopen the hints.",
    ],
    whatHappens:
      "The hints change no setting; the last one's button and Skip only mark them as seen. A first-launch data-folder or WebView2 prompt always takes priority; the hints just wait for their turn. A hint whose control is not on screen (no tile yet) is left out.",
    settings: ["Open automatically on first launch: Expert menu → System & data → System"],
  },
  {
    section: "basics",
    title: "The grid",
    whatItIs: "The main window's grid is a free-placement board of tiles, sized per view.",
    howTo: [
      "Drag a tile to any empty cell.",
      "Drop a tile on an occupied cell to swap the two.",
      "Drop a tile on a view tab above the grid to move it into that view instead.",
      "With \"Prompt in multiple views\" on, hold Ctrl while dropping on a view tab to show the tile in both views.",
      "Change the grid size by right-clicking a view tab or an empty spot of the grid and choosing Grid size.",
    ],
    whatHappens:
      "A tile keeps its cell until moved; the grid never rearranges itself. Shrinking the grid does not delete tiles that fall outside the new size; they stay assigned and reappear once it grows back. A grid can be up to 20x20 by default; \"Max grid size\" in the expert menu raises that limit to 50x50.",
    settings: ["Quick grid-size control, grid border, maximum grid size: Expert menu → Features → Views and quick grid"],
  },
  {
    id: "creatingTiles",
    section: "basics",
    title: "Creating tiles",
    whatItIs: "Beyond plain text, a tile can carry an attached file, a screenshot, or a picked screen color.",
    howTo: [
      "File attach: clicking the tile copies the file itself, not text.",
      "Screenshot tool: capture a region or a whole window into a new tile.",
      "Color picker: pick any on-screen pixel; copies as hex, RGB, or HSL.",
      "Drag and drop: drop a file or image onto the grid.",
    ],
    whatHappens: "The attached file, screenshot, or color becomes the tile's content; a later copy delivers that file, image, or color, never text. A plain text, Markdown, JSON or CSV attachment shows its first lines right in the editor, below the file row, always as plain text.",
    settings: ["File attach, keep a copy of an attached file and delete that copy with its tile, text preview for attachments: Expert menu → Features → Attachments and input", "Screenshot tool: Expert menu → Capture → Screenshot", "Color picker: Expert menu → Capture → Color picker"],
  },
  {
    section: "basics",
    title: "The editor",
    whatItIs: "The editor is a plain text box at heart; a few features such as Markdown preview and private notes add structure and versions to it.",
    howTo: [
      "Open a tile's editor: right-click the tile twice quickly, or Edit from its menu.",
      "Adjust Markdown preview, syntax highlighting, versions, or private notes in the expert menu.",
    ],
    whatHappens:
      "Versions keep every saved change up to the expert-menu cap (20 by default); the oldest go first, all go when the tile leaves the trash. Restore brings one back; right-click a version and choose \"Save as new entry\" to keep it as a separate tile. Private notes are never copied with the text; an export file carries them along. Open text is autosaved as a draft every few seconds; if the window or app closes first, the next start offers it back once (never for a confidential prompt). A copy of Markdown text also carries the rendered version for Word or a mail app, while a plain text field still gets the Markdown text; a confidential prompt always copies text only.",
    settings: ["Markdown preview, syntax highlighting, versions and how many per prompt, private notes, monospace text box, live length counter: Expert menu → Features → Editor", "Similar-prompt hint on save: Expert menu → System & data → Data & maintenance"],
  },
  {
    section: "basics",
    title: "The expert menu",
    whatItIs: "The expert menu holds every optional feature behind its own switch and parameters.",
    howTo: [
      "Open Settings, then the expert menu.",
      "Pick a tab, or type in the search box to scan every tab at once.",
      "Turn on \"Only changed\" to see just what has been adjusted from the defaults.",
    ],
    whatHappens:
      "A feature that ships switched off carries a small dot badge on its label, with a tooltip saying it is off by default. Reset works at three levels: one value's own undo icon, a whole group's reset icon in its heading, or every setting at once from the general reset action. The search also finds settings outside the expert menu, such as the settings window or the backup manager, marked with where they live; a click opens that place.",
    settings: [],
  },
  {
    section: "basics",
    title: "Keyboard-only use",
    whatItIs: "Arrow keys move a focus ring across the grid for keyboard-only copying.",
    howTo: [
      "Use the arrow keys to move the focus ring, Enter or Space to copy.",
      "Tab still moves through buttons and fields everywhere else in the app, as usual.",
    ],
    whatHappens: "The focus ring fades out a short while after the window loses focus, so it does not linger over a tile once another app is in use.",
    settings: [],
  },
  {
    id: "commonQuestions",
    section: "basics",
    title: "Common questions",
    whatItIs: "This section answers the questions that come up most often.",
    howTo: [
      "\"My screenshot came out empty\": screen-capture exclusion is intended; if unwanted, switch on the screenshots option in the expert menu.",
      "\"The app will not start\": it needs the Microsoft WebView2 runtime, offered automatically by the installer.",
      "\"I cannot find a setting\": the expert menu's search box scans every tab at once.",
      "\"A hotkey does not do anything\": another app may already hold that combination, which Prompt Saver then names, keeps stored and retries every minute.",
    ],
    settings: [],
  },
  {
    section: "features",
    title: "Copying",
    whatItIs: "Copying is the sequence between clicking a tile and its text landing on the clipboard.",
    howTo: [
      "Click a tile once to copy.",
      "If auto-paste is switched on (off by default), click again quickly or press Enter to also paste.",
      "If \"Drag prompt into another app\" is switched on (off by default), Alt-drag a tile onto another window to drop its text directly, with no clipboard round-trip.",
    ],
    whatHappens:
      "Chaining combines tiles clicked in a row into one clipboard entry instead of each overwriting the last. The chain button in the top bar starts a chain and the next tap ends it; \"Start chain here\" in a text tile's right-click menu starts one with that tile first. A chain survives switching apps. Ctrl+V in the app window ends a chain started from the tile menu; one started with the chain button only while \"Chain: stays on after copying\" is off.",
    settings: ["Chaining, a chain started from the tile menu, what goes between chained steps, keeping chain mode on after copying: Expert menu → Features → Chain", "Auto-paste on double-click, per-tile hotkeys, Enter after auto-paste, drag-out and which key does it (and whether it drags out or moves), hiding the window after copying, size of the copy bubble: Expert menu → Features → Copying"],
    sketches: ["flowToTarget", "chainSteps"],
  },
  {
    id: "placeholders",
    section: "features",
    title: "Placeholders",
    whatItIs:
      "Placeholder markup inside a tile's text opens a fill-in popup before the finished text reaches the clipboard.",
    howTo: [
      "Type {?PlaceholderName} inside the text.",
      "Or click Insert placeholder under the text box: it opens the placeholder section.",
      "For a self-filling value, click an automatic-placeholder chip under the text box instead of typing it.",
      "Click the tile to copy: the fill-in popup opens automatically.",
      "Enter a value per placeholder, or pick one for choice placeholders, and confirm.",
    ],
    whatHappens:
      "Only the filled-in text reaches the clipboard; the raw {?...} markup is never copied. An automatic placeholder (date, time, clipboard, UUID) is written with an @ in front, {?@date}, and fills itself in with no popup at all. The popup can remember the value last typed for a placeholder and offer it again. Prompts written with the older {#{Name}#} spelling are converted automatically.",
    settings: ["Automatic placeholders, choice placeholders, remember the last selection, remember placeholder values, date and time format: Expert menu → Features → Placeholders"],
    sketches: ["placeholderAnatomy"],
  },
  {
    id: "hotkeys",
    section: "features",
    title: "Hotkeys",
    whatItIs:
      "Hotkeys work from any app: one opens the quick launcher, each tile can have its own, and voice input and screen recording (stop, pause) have theirs too.",
    howTo: [
      "Set the global hotkey in Settings → Hotkeys, row \"Quick launcher\" (default: Ctrl+Alt+P).",
      "Give a tile its own hotkey from its editor.",
      "Choose whether it should paste as well as copy.",
      "\"Hotkeys\" in Settings opens one list: global and per-tile hotkeys on top, searchable, then the keys of every window.",
      "Each row rebinds or clears on the spot.",
      "If a combination is already used, the field explains why instead of accepting it silently.",
    ],
    whatHappens:
      "A combination must include Ctrl or Alt; Shift alone, or a bare key, is refused so ordinary typing is never swallowed. The app hotkey always wins a conflict; among tiles, the first one in the list keeps a combination two tiles happen to share. Importing a backup that carries a colliding hotkey drops the losing one instead of failing the import, and the import summary says how many were dropped. A tile with its own hotkey shows a small keyboard symbol on it.",
    settings: [
      "Global hotkey, all hotkeys: Settings → Hotkeys",
      "Per-tile hotkeys, paste-after-copy: Expert menu → Features → Copying",
      "Hotkey badge: Expert menu → Tiles → Tiles",
    ],
  },
  {
    id: "rotation",
    section: "features",
    title: "Rotation",
    whatItIs: "A tile can hold a list of texts instead of one; each copy serves the next rotation text.",
    howTo: [
      "Switch rotation on first (off in a new installation): Expert menu → Features → Rotation.",
      "In a tile's editor, open \"Advanced options\" and turn on \"Rotation\".",
      "The list of rotation texts then replaces the plain text field.",
      "Add more rotation texts with \"+ Rotation text\"; icons beside each one reorder or remove it.",
      "Choose \"In order\" or \"Random\" (no repeats until every rotation text is used).",
      "Copy the tile as normal: it always serves the next rotation text, never asks which one.",
    ],
    whatHappens:
      "A badge like \"2/5\" counts up on a grid tile, a floating button and a desktop folder member. In order mode it shows the position; in random mode it counts draws in the current round and restarts at 1 once every text was used. The count survives restarts and full backups. With \"Rotate on paste\", a tile also moves on at every real paste, not only on copy.",
    settings: ["Rotation, default \"In order\" or \"Random\", badge, rotate on paste: Expert menu → Features → Rotation. The per-tile switch itself is in the editor under Advanced options."],
  },
  {
    section: "features",
    title: "Floating buttons",
    whatItIs: "Floating buttons are small always-on-top copy buttons that sit outside the main window, over whatever app is in use.",
    howTo: [
      "Right-click a tile, then \"Show floating button\", to pin it as a floating button.",
      "Drag the floating button to move it; right-click it for size, edit, or remove.",
    ],
    whatHappens: "Positions survive app restarts. A button whose saved screen is no longer connected opens on the main screen, marked as parked, and jumps back on its own once that screen returns. An action in the expert menu brings every floating window to the main screen at once.",
    settings: ["Floating buttons, floating button opacity and text size, bring all floating windows back: Expert menu → Features → Floating buttons & folders"],
  },
  {
    id: "folders",
    section: "features",
    title: "Folders",
    whatItIs: "The same gesture groups things in two places: drop one item onto another of its own kind to gather it into a folder.",
    howTo: [
      "Drag one floating button onto another to make a folder on the desktop.",
      "On the main grid, hold Shift and drag one tile onto another to make a folder in the grid.",
      "Drag a member back out to free it.",
    ],
    whatHappens:
      "Without Shift a tile dragged onto another just swaps places, while a tile dropped onto an existing folder joins it with no key. A folder lives where it was made, in the grid or on the desktop. A desktop folder shows up to four member previews; its tooltip names the first two and gives the total. A grid folder shows its members as small cards, with the name where there is room, and a count badge in the corner. Dragging a member out frees it, and the folder dissolves once one member is left; a tile belongs to only one grid folder at a time.",
    settings: ["Folders: Expert menu → Features → Floating buttons & folders"],
    sketches: ["folderTypes"],
  },
  {
    section: "features",
    title: "Tray",
    whatItIs: "The tray icon's right-click menu offers quick access without opening the main window.",
    howTo: ["Right-click the tray icon.", "Pick an item from \"Recently used\" or \"Favorites\" to copy it immediately."],
    whatHappens: "The menu copies straight from the tray; the main window never has to open for this. The menu is drawn as a rounded window in the app's own theme; switch that off for the plain Windows menu. Typing in the tray menu's search field opens the quick launcher with what you typed.",
    settings: ["Windows 11-style menu, search field, recently used section, favorites section, entry counts: Expert menu → Features → Tray menu"],
  },
  {
    section: "features",
    title: "Quick launcher",
    whatItIs:
      "The quick launcher is a small always-on-top popup that searches every tile's name and text as you type: a plain substring match, not a fuzzy one, so a name hit ranks above a text hit but a typo will not find a match.",
    howTo: ["Press Ctrl+Alt+P, or the configured hotkey, from anywhere.", "Type to search, then click or press Enter on a result to copy it."],
    whatHappens: "The launcher closes itself right after copying, so it never lingers on screen. A line at the bottom lists its keys.",
    settings: [],
  },
  {
    section: "features",
    title: "Multiple views",
    whatItIs:
      "A view is one grid page with its own size and arrangement.",
    howTo: [
      "Click plus next to the view tabs to add a view.",
      "Right-click a tab to rename, resize, recolor, or delete it.",
      "Move a tab with \"Move further left\" or \"Move further right\" in its menu, or drag it onto another tab.",
    ],
    whatHappens: "A tile normally sits in exactly one view (adding it elsewhere moves it there) unless \"Prompt in multiple views\" is on. Deleting a view does not delete the tiles placed on it; a tile also shown in another view keeps working there.",
    settings: ["Multiple views, tile in several views, drag onto a view tab, maximum views: Expert menu → Features → Views and quick grid"],
  },
  {
    section: "features",
    title: "Voice input",
    id: "voiceDictation",
    whatItIs: "The microphone button {icon:mic} turns speech into text, with a local Whisper model on your PC by default or through Microsoft's online speech recognition if you choose it.",
    howTo: [
      "Click the microphone icon next to the input bar, or in a tile's editor.",
      "Speak; the text appears as it is recognized.",
      "Click the icon again, press ESC, or save/close to stop.",
    ],
    whatHappens:
      "A new installation recognizes speech with a local Whisper model, so no audio leaves your PC. Microsoft's online recognition is used when you choose it, or on a PC without AVX2: your audio then goes to Microsoft while you speak. It starts only after you agree in the consent dialog, which also turns on online speech recognition in Windows; switching off \"Allow online recognition\" withdraws that consent. Spoken words like \"comma\" or \"new line\" become punctuation; say \"literal\" before a word to type it instead. Whisper sets punctuation by itself, so there such a word only counts when you say it on its own, between two pauses. The local Whisper model recognizes the language chosen under \"Voice input language\", or the app language while that is left on its automatic entry. With the global hotkey, the text goes to the clipboard, is pasted, or lands in the input bar, as set under \"Voice input hotkey target\". The tray tooltip shows \"Recording…\" while voice input runs. \"Recognition\" under Voice input in the expert menu chooses between a local Whisper model that runs fully on your PC, so no audio leaves it, and the online recognition. A new installation starts on Whisper (a PC without AVX2 starts online, an older installation keeps its choice): the first click on the microphone opens the model manager with the model for your PC marked. \"Whisper models…\" opens it any time: it asks once before a download and lets you switch between downloaded models or delete one. \"Change storage location…\" moves every model file to a folder you pick, also to another drive; the files are copied and checked before the old place is emptied, and a failure leaves everything as it was. It is not possible while a download or voice input is running. \"Restore default\" brings the models back. Besides Base, Small and Large Turbo it offers bigger ones: Large Turbo 8-bit and full precision, and Large v3 compact and full precision (3.1 GB). Each shows its exact file name and a \"Download page\" link to its page on Hugging Face. A model that needs more memory than your PC has can be downloaded but not used, and says how much it needs. It needs a processor with AVX2. “Use graphics card” can speed up Whisper on a compatible card. If the card cannot run the model, recognition continues on the processor. “Keep model loaded for” sets how long the model stays in memory after voice input (60 minutes by default), for the card and the processor alike. “Load model at app start” loads it in the background after the app starts, so the first voice input does not have to wait.",
    settings: ["Voice input, recognition engine, microphone, punctuation commands, auto-capitalize, silence auto-stop, insert position, global hotkey: Expert menu → Features → Voice input", "Whisper models, graphics card, keep model loaded, load model at app start: Expert menu → Features → Whisper (local)"],
  },
  {
    section: "features",
    title: "Language packs",
    whatItIs: "Text recognition and Windows speech recognition use Windows' own language packs and the same install dialog. Each needs its own pack; the local Whisper model needs none.",
    howTo: [
      "Choose the language under \"Text recognition language\" or \"Voice input language\" in the expert menu; the lists show installed packs.",
      "With no pack installed, text recognition offers the install dialog in a message, and Windows speech recognition opens it directly.",
      "Installing a pack needs administrator rights: Windows asks for them once, through its own confirmation prompt.",
      "\"Manage text recognition languages…\" or \"Manage Windows speech packs…\", below the language dropdown in the expert menu, reopens this dialog any time.",
    ],
    whatHappens:
      "On some Windows builds even listing what is installed needs administrator rights; if so, a button re-runs that check through the same elevation prompt. A background watcher notices when an installed pack's version changed or a Windows update silently removed it, and flags it without reinstalling right away. Put the notice off for a week with its \"Later\" button.",
    settings: [],
  },
  {
    section: "capture",
    title: "Screenshot tool",
    whatItIs: "The screenshot tool captures part or all of the screen, ready to paste, mark up, or keep as a file or tile.",
    howTo: [
      "Click the camera icon.",
      "Drag a region, or click a window to capture it whole.",
      "The screenshot editor opens: save the shot as a file or a tile there, or just close it and paste.",
      "Right-click the camera icon to take a screenshot from its menu, or choose \"Manage screenshots…\" to browse, open, copy or delete the screenshots you saved.",
    ],
    whatHappens:
      "The app's own windows are hidden for the moment of capture so they never end up in the shot. The result reaches the clipboard immediately; saving it as a tile or file is a separate, optional step. Saving into the screenshots folder never replaces an existing file; it takes the next free name.",
    settings: ["Screenshot tool, save location, format and quality, capture delay: Expert menu → Capture → Screenshot", "Always save screenshots: Expert menu → Capture → Screenshot"],
  },
  {
    section: "capture",
    title: "Screenshot editor",
    id: "screenshotEditor",
    whatItIs: "Opens right after a capture, before the shot is saved: crop, mark up, and annotate it before it becomes a tile.",
    howTo: [
      "Take a screenshot; the editor opens automatically over the capture.",
      "Pick a tool from the toolbar: crop, pen, marker, line, arrow, rectangle, ellipse, text, step number, pixelate, focus area, or hand.",
      "Drag the edges or corners of the frame to crop.",
      "Right-click a rectangle, ellipse, line, arrow or pixelated area to duplicate or delete it; a focus area can only be deleted.",
      "Arrow keys move the selected shape, Ctrl+arrow resizes it, Shift takes bigger steps, ESC deselects.",
      "\"Resize\" changes the image's real pixel size; \"Show original\" (or V) shows the untouched capture while held, a tap locks it.",
      "Half a second after the last change the edited image is copied, so you can paste it right away.",
      "The bottom bar saves the shot as a file, turns it into a tile or starts a new screenshot.",
      "\"Copy and close\" (also ESC) keeps the result on the clipboard; with unsaved edits it asks first.",
    ],
    whatHappens:
      "Every edit is one undo step, up to 50 of them; a duplicate, a delete, a resize and a run of arrow-key moves each count as one. Pixelate always samples the original screenshot, never an edited layer, so blurring never smears earlier marks. Snap-to-edges lines a shape up with the image border, its center and other shapes, with a thin guide line; hold Alt to drag freely.",
    settings: ["Screenshot editor, default tool, snap to edges, text background, default color: Expert menu → Capture → Screenshot editor. The editor remembers the last size you used for each tool. It also opens with the tool you used last, unless a fixed default tool is set.", "Mouse wheel on number fields: Expert menu → Capture → Both editors"],
  },
  {
    section: "capture",
    title: "Open a file in the editor",
    whatItIs: "Opens an existing picture or video in whichever editor its content calls for, instead of only ever reaching an editor through a fresh capture or recording.",
    howTo: [
      "Right-click the screenshot {icon:screenshot} or record {icon:record} button, choose \"Open a file in the editor\" and pick the file.",
      "Or right-click an image or video tile or library row and choose Edit image or Edit video.",
      "Edit as usual; saving asks where to put the result.",
    ],
    whatHappens:
      "The file's content decides which editor opens, not its extension: a video saved with a picture extension still opens the video editor. The editor always works on a copy, so the original file is never changed; the save dialog starts in the original file's own folder. A file over 2 GB is rejected before it loads.",
    settings: [],
  },
  {
    section: "capture",
    title: "Screen recording",
    id: "screenRecording",
    whatItIs: "Records a window, a screen, or a dragged region as a video, next to the screenshot tool.",
    howTo: [
      "Click the record button {icon:record}.",
      "Pick a window, drag a region, or click empty desktop for the whole screen, in the same overlay as the screenshot tool.",
      "An optional countdown runs first; a control bar sized to your screen then shows time and size, two audio mute buttons, and Pause/Resume, Stop and Discard.",
      "Two optional global hotkeys and the tray menu can also stop or pause it.",
      "A window recording over all screens or the current screen gets a button that switches its target without starting over.",
      "Stopping shows the result with Save, Video editor, Show in Explorer and Discard; More… holds As tile, Save as…, Copy and the save folder.",
      "Right-click the record button to start or stop a recording, or choose \"Manage recordings…\" to browse, play, export or delete your recordings.",
    ],
    whatHappens:
      "The recording is always written as MP4 (H.264); the quality steps Small, High and Lossless trade file size for detail. A format setting can convert it afterward to WebM, AVI or GIF (GIF: at most 30 seconds, no sound). Every format other than MP4, and Lossless, needs ffmpeg. The app offers to download it when needed. System audio and microphone record into separate tracks; the microphone track stays silent until you add it in the video editor. While the microphone is on automatic, the recording follows the Windows default; a microphone you picked yourself ends only its own track when you unplug it. \"Video editor\" opens the editor; closing the dialog without saving or copying discards the clip. Drag the bar anywhere; it then stops following the window, and it is never part of the video. If the recorded window closes, the recording stops and keeps what it has. \"Manage recordings…\" opens the recordings manager: a preview tile per recording, sorting, filters and search by name. A click shows a recording large and playable, with buttons to edit, copy, export or delete. Deleted files wait in \"Recently discarded\" for a while. Unused recordings are deleted after 90 days by default (0 keeps them forever). The optional keys overlay records key names and times, typed letters included, and skips a password field only when Windows reports it; for a recording with confidential input, turn on \"Shortcuts only\".",
    settings: ["Screen recording, countdown, bitrate, quality, format, recording folder and cleanup: Expert menu → Capture → Screen recording", "Cursor, audio sources and device, stop/pause hotkeys, tray entries, keys overlay, frame around a recorded region and its color: Expert menu → Capture → While recording"],
  },
  {
    section: "capture",
    title: "Camera recording",
    whatItIs: "Records the camera into its own video, alone or next to a screen recording.",
    howTo: [
      "Turn on camera recording in the expert menu.",
      "Right-click the record button {icon:record} and choose \"Record camera\".",
      "In its window, check the live preview, pick the audio source, resolution and folder, then Start.",
    ],
    whatHappens:
      "The camera window stays open and on top the whole time it records, so the camera never runs unnoticed. The camera goes into its own file and is never burned into a screen recording. Started during a screen recording, the camera keeps the point where it joined. Stop the screen recording first and the camera second: the video editor then opens the screen recording with the camera laid on top as an overlay that can still be moved. Stopped the other way round, the camera video opens on its own.",
    settings: ["Camera recording, default camera, resolution, frame rate: Expert menu → Capture → Camera recording"],
  },
  {
    section: "capture",
    title: "Video editor",
    whatItIs: "A small editor for a finished recording or any attached video, opened from the recording's own result dialog or a video prompt's right-click menu.",
    howTo: [
      "From a fresh recording: click Video editor in the result dialog; from a saved video prompt: right-click it and choose \"Edit video\".",
      "Trim, crop, change speed, fade in or out, and resize by typed dimensions, a percentage or a preset.",
      "Add image, frame, text, pixelate or focus area overlays on the timeline.",
      "Export: only trimming takes a lossless fast path; otherwise the clip re-encodes once.",
    ],
    whatHappens:
      "Nothing is processed until you export: the live preview plays your edits directly. The preview itself zooms with the scroll wheel (up to 8×) and pans by dragging (middle button always, left button once zoomed in), for placing a small overlay precisely. The export destination is an editable field: type a path, or use \"Export to…\" to keep the file name and change only the folder; after an export, \"Save as…\" moves the finished video elsewhere. \"Copy\" next to the field skips naming: it exports into a temporary copy (removed once it is an hour old, while the app runs or at a later start) and puts the finished file on the clipboard. GIF never carries audio and is capped in resolution. \"Add a video\" lays another clip on top as an overlay, and the Keys overlay turns the keys pressed during a recording into a keyboard picture. Dragging a crop box or overlay snaps to the frame edges, its center and other overlays; hold Alt to drag freely. Unfinished edits are remembered: reopening the same recording offers to continue. An existing file is never replaced; the export takes the next free name.",
    settings: ["Video editor, snap to edges: Expert menu → Capture → Video editor", "Remember unfinished video edits, and for how many days: Expert menu → Capture → Both editors"],
    sketches: ["editorTimeline"],
  },
  {
    section: "capture",
    title: "Text recognition (OCR)",
    id: "ocr",
    whatItIs: "Pulls text out of a screenshot or an image file using Windows' own on-device recognizer. It runs fully offline and nothing leaves the machine.",
    howTo: [
      "From the input bar: click the text recognition button {icon:ocr} to read a screenshot, or right-click it for an image file or the clipboard picture.",
      "Review the result, then copy it or choose \"Create as prompt\".",
    ],
    whatHappens:
      "Recognition runs entirely on the device through Windows' own engine. The result dialog can auto-copy the text and join broken lines back into paragraphs, both switchable. If a language pack is missing, a message offers a button to the same install dialog voice input uses; see \"Language packs\".",
    settings: ["Text recognition, auto-copy the result, join lines, recognition language: Expert menu → Capture → Text recognition"],
  },
  {
    section: "capture",
    title: "Color picker & pick history",
    id: "colorPicker",
    whatItIs: "The color picker reads any on-screen pixel as hex, RGB, or HSL.",
    howTo: [
      "Click the color picker icon in the input bar.",
      "Move the loupe to the pixel wanted; scroll or use plus/minus to zoom.",
      "Click to copy the color; right-click the color picker icon to reopen the last few picks.",
    ],
    whatHappens:
      "Nothing is ever saved to a tile automatically; a pick only reaches the clipboard. The pick history holds the last few colors and survives a restart, capped by its own setting.",
    settings: ["Color picker, zoom, format, pick-history length: Expert menu → Capture → Color picker"],
    tip: "Pick a color format (hex, RGB, or HSL) from the message that appears right after a pick.",
  },
  {
    section: "tiles",
    title: "Tile behavior & appearance",
    whatItIs: "These settings control how a tile reacts to the mouse and what it looks like.",
    howTo: [
      "Right-click a tile for its menu: edit, show a floating button, hide in this view, delete, and more.",
      "Right-click a tile twice quickly to open its editor straight away.",
      "Ctrl+click a tile to select it; while selecting, every tile shows its checkbox.",
      "Drag a tile to any grid cell; drop it on an occupied cell to swap.",
      "Turn on hover lift, shadows, badges and similar looks in the expert menu.",
      "Pick a tile style there: bold, uppercase, monospace, italic, shadowed names, compact or gradient.",
    ],
    whatHappens: "These are interaction and looks only; none of them change what a tile copies.",
    settings: [
      "Tile menu: Expert menu → Tiles → Tiles",
      "Dim until hovered, lift on hover: Expert menu → Tiles → Tiles",
      "Type badges, shadows, rounded corners, tile style (bold, uppercase, monospace, italic, shadowed names, compact, gradient): Expert menu → Tiles → Tile appearance",
    ],
  },
  {
    section: "tiles",
    title: "Media",
    whatItIs: "These settings control tiles that carry a video or an image.",
    howTo: [
      "Attach a video or image to a tile: file attach, paste, or drag and drop.",
      "Adjust playback and privacy-leaning looks in the expert menu.",
    ],
    whatHappens: "Video settings (autoplay, mute, loop, volume) apply to every video tile; blurring only changes how media looks, never what gets copied. The library and copy history also show a video's length on its thumbnail, and its resolution and file size in the tooltip; the main grid never shows either.",
    settings: ["Video controls, autoplay and loop, mute, default volume: Expert menu → Tiles → Media", "Blur media until hover: Expert menu → System & data → Privacy", "Accent border and rounded corners around media: Expert menu → Tiles → Media", "Duration/resolution/size in the library and copy history: Expert menu → Tiles → Media"],
  },
  {
    section: "tiles",
    title: "Favorites",
    whatItIs: "A star marks a tile as a favorite for quick access later.",
    howTo: ["Use \"Add to favorites\" from a tile's right-click menu, or the star in the library.", "A favorite tile shows a small star in its top-right corner.", "Filter the library by the star chip to see only favorites."],
    whatHappens: "Starred prompts can be filtered in the library with the star chip.",
    settings: ["Star badge on tiles: Expert menu → Tiles → Tiles"],
  },
  {
    section: "tiles",
    title: "Tooltips",
    whatItIs: "Hovering a tile shows the first 600 characters of its text, its length, and any private note.",
    howTo: ["Hover a tile and wait a moment."],
    whatHappens: "The tooltip hides itself after 15 seconds even if the mouse stays put.",
    settings: ["Show tooltips on hover: Settings → Appearance", "Note in the tile tooltip: expert menu, group \"Editor\" under \"Features\""],
  },
  {
    id: "appearanceThemes",
    section: "appearance",
    title: "Appearance & themes",
    whatItIs: "Seven built-in themes cover System, Light, Dark and four accent styles: Programmer, Neon Violet, Ocean and Cyberpunk.",
    howTo: ["Pick a theme from Settings.", "Open the theme editor, once enabled, to change the accent and background of any theme and save a custom one."],
    whatHappens: "\"System\" follows the OS light or dark setting live. A custom theme is saved separately; the built-in it was based on stays untouched.",
    settings: [
      "Theme choice: Settings",
      "Theme editor: Settings → Theme → \"Custom theme…\"",
      "Own themes on or off: Expert menu → Appearance → Visual",
      "Frosted dialogs, hidden scrollbars: Expert menu → Appearance → Visual",
    ],
    tip: "Switching \"Own themes\" off also removes the “Custom theme…” entry from the theme list.",
  },
  {
    section: "appearance",
    title: "Theme editor",
    whatItIs: "The theme editor changes the accent color and the background of any built-in theme and saves the result as a new theme.",
    howTo: [
      "Open Settings and pick \"Custom theme…\" in the theme list.",
      "\"Own themes\" must be on.",
      "Pick a base theme, change its accent and background, and save under a new name.",
    ],
    whatHappens: "A custom theme appears in the regular theme dropdown alongside the built-ins; deleting it does not affect the theme it was based on.",
    settings: [],
  },
  {
    section: "appearance",
    title: "Scaling & zoom",
    whatItIs: "One size setting scales the whole interface.",
    howTo: ["Open Settings and find the interface size.", "Pick a larger or smaller size."],
    whatHappens: "The main window and its dialogs grow or shrink together. The small separate windows, such as floating buttons and the quick launcher, keep their size.",
    settings: ["Interface size: Settings"],
  },
  {
    id: "librarySearch",
    section: "library",
    title: "Library & search",
    whatItIs: "The library lists every tile as a searchable, filterable list, unlike the grid, which shows only what fits.",
    howTo: [
      "Click the library button {icon:library} in the toolbar to open it.",
      "Type to search, or use the type filter to narrow the list.",
      "Click a row to copy.",
      "The Close after copy box beside the search field decides whether copying closes the library.",
      "Right-click a row to edit, duplicate or delete it, or drag the row onto the grid.",
      "Add tags in the editor, or to several rows with \"Select\".",
      "Pin a search with the bookmark button in the field: it stays at the top of the recent searches.",
      "Pick two rows and click \"Compare\" in the selection bar to see both side by side with the differences marked.",
    ],
    whatHappens:
      "In the comparison, either side's text can be taken over into the other. An optional setting reads text out of attached pictures so the search finds it too; a hit found only there carries a \"found in image\" badge. That text is never shown, exported or synchronized, and its length is capped. Removing or replacing the picture clears it; switching the setting off removes it from every tile, the trash included.",
    settings: ["Fuzzy search, type filter, recent searches, focus on opening, entries per search list (library, Search everything, quick launcher), index text inside attached pictures: Expert menu → Library & copy history → Search", "Smart sort, multi-select for batch actions, image and video previews in the rows: Expert menu → Library & copy history → Display"],
  },
  {
    section: "library",
    title: "Search everything",
    whatItIs: "One search box for tiles, copy history, attachments, views, settings and this help, all at once.",
    howTo: [
      "Click the magnifier in the toolbar, or press Ctrl+K.",
      "Type at least two characters; hits appear in groups.",
      "The chips under the field limit the search to one kind, for example only settings.",
      "Move with the arrow keys and press Enter, or click a hit.",
    ],
    whatHappens:
      "Enter does what fits the hit: it copies a tile or copy history entry, opens an attachment, switches to a view, opens and highlights a setting, or opens the help article. Each group shows a few hits and a \"Show … more\". With the box empty, recent searches are offered. ESC, a click outside, or the magnifier again closes it.",
    settings: ["Search everything: Expert menu → Library & copy history → Search"],
  },
  {
    section: "library",
    title: "Tags",
    whatItIs: "Tags are free-form labels assigned to tiles, used to filter the library.",
    howTo: [
      "Type a tag name in a tile's editor to add it, or pick an existing one.",
      "Use the tag filter row in the library to narrow the list.",
      "To archive a tile, choose \"Archive\" in its menu: it gets the archive tag and leaves the grid and the list until you show it again.",
    ],
    whatHappens: "Renaming, merging, or deleting a tag from the tag manager applies everywhere it is used, in one step. The archive is an ordinary tag with a reserved name: an archived tile still turns up in search and stays in exports and backups, and \"Unarchive\" in the same menu brings it back.",
    settings: ["Archive tag: Expert menu → Library & copy history → Display"],
  },
  {
    section: "library",
    title: "Copy history",
    whatItIs: "Copy history logs what was copied and when, in the app and, if switched on, in other apps.",
    howTo: [
      "Open the Library and choose the Copy history tab.",
      "Search, or filter by type and, while copies from other apps are recorded, by source.",
      "A time range narrows the recently copied list to today or the last 7 or 30 days.",
      "Delete a single row, or clear the whole copy history.",
    ],
    whatHappens: "Copy history older than the retention setting is dropped automatically (30 days for a new install, adjustable, 0 sets no time limit). Apart from that, only the newest entries are kept: 100 by default, set under \"Copy history entries\". The copy history is one list. The sort field switches between Newest first, Oldest first, Most used (top 20) and Grouped by prompt. Grouped shows one row per prompt (its most recent copy) instead of every event.",
    settings: ["Retention: Expert menu → Library & copy history → Copy history", "Skip an entry that repeats the copy before it: Expert menu → Library & copy history → Copy history"],
  },
  {
    section: "library",
    title: "Copies from other apps",
    whatItIs: "When switched on, the copy history also records text copied anywhere on the system, marked as copied elsewhere.",
    howTo: [
      "Turn on \"Record copies from other apps\" in the expert menu.",
      "Copy text anywhere on the system as usual.",
      "Open Library → Copy history, set the source filter to \"Elsewhere\" and save the useful entries as tiles.",
    ],
    whatHappens:
      "Nothing is watched until it is turned on. Copies shorter than the minimum length are ignored, and the oldest of these entries drop once they pass their cap. A copy that looks like a password (one line, no spaces, mixed letters, digits and symbols) is never added; it is a best guess, so it skips rather than risks keeping one. Switching the watcher off asks whether to keep or delete what was collected; closing that question keeps it. Clearing the inbox offers an undo button on its message.",
    settings: ["Minimum length, cap: Expert menu → Library & copy history → Copy history"],
  },
  {
    section: "system",
    title: "System",
    whatItIs: "System settings cover app-wide behavior that is not about any single tile.",
    howTo: ["Open the expert menu's System group for the data folder, taskbar progress and the video tools download."],
    whatHappens:
      "The update check in Settings → System never installs anything without asking first. Changing the data folder moves the existing database there. Long jobs can fill the taskbar icon as a progress bar; a video export and the video tools download also show the time left.",
    settings: [
      "Data folder, taskbar progress, video tools download: Expert menu → System & data → System",
    ],
  },
  {
    section: "system",
    title: "Toolbar",
    whatItIs: "The toolbar settings control which buttons the top bar and the input bar show.",
    howTo: [
      "Right-click the top bar to show or hide its buttons; features themselves are switched in the expert menu.",
      "Hide the top bar or the input bar: right-click the gear or the top bar.",
    ],
    whatHappens: "Hiding a button only hides it; the feature behind it, if any, keeps working through its own hotkey or menu entry.",
    settings: ["Library button in the top bar and double-click on the bar buttons: Expert menu → System & data → System; logo, title and bar buttons: right-click the top bar.", "Quick grid-size control and showing it on hover only, multiple views: Expert menu → Features → Views and quick grid"],
  },
  {
    section: "system",
    title: "Privacy",
    whatItIs: "These settings keep this window's contents out of screenshots, screen shares, and passers-by.",
    howTo: [
      "Turn on media blur in the expert menu, as needed.",
    ],
    whatHappens:
      "With \"Allow screenshots of {app}\" switched off, the window is invisible to screenshot and recording tools, including its own, so if a capture comes out empty, check that switch first. A single prompt can also be marked confidential; see \"Confidential prompts\".",
    settings: [
      "Allow screenshots of {app}, Blur media until hover: Expert menu → System & data → Privacy",
      "Mark a prompt confidential, vault lock timeout: Expert menu → System & data → Privacy",
    ],
  },
  {
    id: "confidentialTiles",
    section: "system",
    title: "Confidential prompts",
    whatItIs: "A confidential prompt keeps its text encrypted with a vault password that only you know.",
    howTo: [
      "Turn on confidential prompts in the expert menu.",
      "Tick \"Confidential\" in a tile's editor and save.",
      "The first time, set a vault password and save the recovery file it offers.",
      "Later, enter the password to view or copy those prompts.",
      "They lock again after 15 minutes (adjustable, 0 keeps them open until you quit).",
    ],
    whatHappens:
      "The password is never stored. Forgetting it loses those prompts for good, unless you saved the recovery file: \"Unlock with recovery file\" in the password dialog sets a new password with it. Save a new recovery file any time from the backup manager; it replaces the old one on this PC, while older backups still open with the password or file they were made with. \"Renew vault key\" in the backup manager seals everything again with a new key and recovery file, so only your password (a new one if the old one was too short) and the new file open this PC's vault. Backups made before still open with the old ones, and restoring one brings the old vault back: delete them if someone else may know the old secret. A JSON export containing confidential prompts asks whether to keep them encrypted or leave them out; CSV and TXT always leave them out. They are never written to the sync folder and never get an editor draft.",
    settings: ["Confidential prompts, lock after how many minutes: Expert menu → System & data → Privacy"],
    tip: "Write the vault password down somewhere safe before marking anything confidential.",
  },
  {
    section: "system",
    title: "Updates & security",
    whatItIs: "An optional update check looks for a newer version and only talks to the update server.",
    howTo: [
      "Answer Yes when the app asks on first launch whether it may check for updates, to be notified of a new version.",
      "The app checks once a day; switch off \"Check for updates automatically\" in Settings to stop the automatic checks.",
      "Accept an offered update to download and install it with one click.",
      "The portable version, and an install for all users on a standard account, open the release page instead.",
    ],
    whatHappens:
      "On first launch the app asks whether it may check for updates; until you answer, it never goes online. The update check and, if that runtime is missing, a first-run download of the Microsoft WebView2 installer are the only network traffic the app starts on its own. A downloaded update is verified against a published checksum before it runs. A missing or mismatching checksum blocks the install. Installed and portable builds offer a one-time ffmpeg download when a video feature needs it. The download starts only after you agree. The About window, next to \"Check for updates\" in Settings, shows the version, the full history of changes and every bundled open-source component with its license.",
    settings: ["Automatic update check: Settings"],
  },
  {
    section: "system",
    title: "Command line",
    whatItIs: "The program file also works as a command line tool, for scripts and quick jobs without opening the window.",
    howTo: [
      "Open a command prompt and run the program file with --help to see every command.",
      "List, read, copy, add, edit, delete and restore tiles, manage tags and views, search, export, import, and make or restore backups.",
      "Add --json for machine-readable output, and --yes to any command that changes something.",
    ],
    whatHappens:
      "If the app is already running, the command goes to it and its answer is printed; otherwise the command runs on its own without a window. Only one copy ever touches the data at a time. Without --yes a changing command only says what it would do. Folder locations, the vault, the backup password and recording copies from other apps cannot be changed from here, only in the app.",
    settings: [],
  },
  {
    section: "system",
    title: "Demo mode",
    whatItIs: "Demo mode swaps the whole window to a sample library, so a demonstration or a screenshot never shows anything real.",
    howTo: [
      "Start the app with the argument --demo (for example from a shortcut); it opens the sample library.",
      "Show or try anything; a marker stays visible the whole time.",
      "Start the app once with --demo-off to go back to your own data.",
    ],
    whatHappens:
      "The sample library is built fresh each time and covers most features: tiles with and without a picture, a placeholder, tags, a favorite, two views, a folder, an attachment and, if ffmpeg is installed, a video. Your own data is never opened or changed while it runs. Anything changed during the demo is discarded when it ends. There is no switch for it in the window, and it is refused while another copy of the app is running.",
    settings: [],
  },
  {
    section: "data",
    title: "Where your data lives",
    whatItIs:
      "Your library and settings live in one local SQLite database plus its small companion file; attached files, recordings and backups sit in folders next to it.",
    howTo: [
      "Installed: the data folder is under AppData, shown and changeable in the expert menu.",
      "Portable: the data folder sits next to the exe, so it all fits on a USB stick.",
    ],
    whatHappens:
      "A portable copy with an empty library that finds an installed one offers to copy it over; the installed data stays where it is. The other way round is not detected: use \"Export backup\" and \"Import backup\" in the backup manager. Pointing the data folder at a cloud-synced folder shows a warning, again at every start while it stays there, and a small lock file then tracks which computer uses the database. Another computer that finds a fresh lock opens everything read-only and says so in a banner; a lock nobody refreshed for a while is taken over.",
    settings: ["Data folder: Expert menu → System & data → System"],
  },
  {
    id: "backupManager",
    section: "data",
    title: "Backup manager",
    whatItIs: "The backup manager creates encrypted, compressed snapshots of the entire library and settings.",
    howTo: [
      "Open the Backup manager from Settings.",
      "Set automatic backups under Schedule and how many to keep under Keep backups, or create one manually.",
      "The overview shows the newest and next backup, their count and size, plus Back up now, Open in Explorer, Export backup and Import backup.",
      "Under Windows account, \"Back up for another PC\" saves a password-protected file for a Windows reinstall or another PC.",
      "Restore from the list under \"Backups\", choosing data only, settings only, or both.",
    ],
    whatHappens:
      "Retention tiers (daily, weekly, monthly, yearly) thin out older snapshots automatically. The same page has a storage breakdown of what takes up disk space. One row per kind of kept data (trash, copy history, copies from other apps, recordings, temporary exports, edit states) shows its size and retention. The retention can be changed right there, and a button cleans up on the spot. Each snapshot can open its contents: counts, the newest change, the version that made it, and every tile it holds, searchable and sortable. A restore never picks single tiles: it covers all data, all settings or both. A long backup list folds by month; an open month shows its three newest snapshots, and a button shows the rest. Your data is tied to your Windows account, so after reinstalling Windows or on another PC only an exported backup opens; without a backup password, one is asked for first.",
    settings: [
      "Interval, retention tiers, password, restore scope: Backup manager (a page of the settings)",
    ],
  },
  {
    id: "importExport",
    section: "data",
    title: "Import & export",
    whatItIs: "A CSV, TXT or JSON export covers the prompts alone; a full backup file also holds the settings and the layout.",
    howTo: [
      "Use Import or Export in Settings → Data.",
      "\"Export…\" opens the save dialog, where you pick the format as the file type (JSON keeps the most).",
      "An import from a file first shows each entry's name and whether you already have it.",
      "A full backup is restored in the Backup manager.",
      "Confirm to actually import, or cancel and nothing changes.",
      "Import → \"From folder…\" in Settings turns a folder of .md or .txt files into tiles, one per file, after a preview with a checkbox per file.",
    ],
    whatHappens: "CSV, TXT and JSON all carry each prompt's name, rotation texts, tags, note, color and picture; an attached file is kept only as its path. Only JSON also keeps favorites and confidential prompts, the latter without their picture. Hotkeys, layout and settings are in none of the three; use a full backup for those. Fill-in and choice placeholders are written with the value typed last, else their default, else nothing; automatic ones such as {?@date} stay as they are. Only a full backup keeps your placeholders. An import reads the format from the file extension. A folder import only reads: nothing is moved or deleted. The file name becomes the name, each sub-folder becomes a tag, and an unreadable file is grayed out with the reason.",
    settings: [
      "Folder import depth and file limit: Expert menu → System & data → Data & maintenance",
    ],
  },
  {
    section: "data",
    title: "Markdown folder sync",
    whatItIs:
      "Folder sync mirrors every text tile as its own readable Markdown file in a chosen folder.",
    howTo: [
      "Turn it on and pick a folder in the expert menu.",
      "Edit a tile normally, or edit its Markdown file directly; both directions stay in sync.",
    ],
    whatHappens:
      "The Markdown files are plain text: anyone with access to the folder can read them, so keep sensitive tiles out of a shared or cloud folder. A confidential prompt is never written there, and a file never changes one. A tile with an attached file, image or PDF syncs as a reference to its path, so another computer needs the same path. The file name is the tile's fixed id: renaming a file by hand makes a second tile. Deleting a file does not delete its tile (it is written again next round); deleting a tile removes its file and moves the tile to the trash on every other computer using the folder. If both sides changed, one wins and the losing text is kept as a version or as a conflict copy beside the file. Files this app did not write are never changed or deleted, and a file over 8 MB is skipped. Picking another folder asks whether to delete the old one; only files this app wrote are removed, and nothing if anything unknown is in it.",
    settings: ["Markdown folder, sync folder: Expert menu → System & data → Data & maintenance"],
  },
  {
    id: "trash",
    section: "data",
    title: "Trash & restoring tiles",
    whatItIs: "A deleted tile moves to the trash first, not straight to permanent deletion.",
    howTo: [
      "Delete a tile as normal: it goes to the trash, and Undo brings it back.",
      "Open the trash from the expert menu's data group.",
      "Restore a tile from there, or let retention clear it automatically.",
    ],
    whatHappens:
      "Retention is set in days; zero means keep forever. Restoring places the tile in the active view's first free cell, not necessarily its original view or cell. Its hotkey comes back too, unless something else uses that combination by now. It does not bring back a floating button or folder membership; set those up again.",
    settings: ["Trash retention: Expert menu → System & data → Data & maintenance"],
  },
  {
    section: "data",
    title: "Undo button",
    whatItIs: "Some actions outside the trash offer a one-step undo right on their confirmation message.",
    howTo: [
      "Delete a view, clear the copy history, delete a tag, or run a batch delete or tag change.",
      "Click Undo on the message that appears.",
    ],
    whatHappens:
      "Only the latest action can be undone; a newer one replaces it, and the button goes away with the message after a few seconds.",
    settings: [],
  },
  {
    section: "data",
    title: "Duplicate finder",
    whatItIs: "The duplicate finder flags tiles that are textually very similar without deleting anything.",
    howTo: [
      "Click \"Find duplicates\" in the library.",
      "Review each flagged pair side by side.",
      "Keep one, or mark the pair as not a duplicate to stop it being flagged again.",
    ],
    whatHappens:
      "Matching compares each tile's main text (or its name, if it has no text) by similarity, not by exact match; the threshold controls how close counts as close enough. A tile with rotation is only compared on its first text. The only way in is the \"Find duplicates\" button in the library; the expert menu holds its on/off switch, the check after an import and the threshold.",
    settings: ["Duplicate finder, similarity threshold: Expert menu → System & data → Data & maintenance"],
  },
  {
    section: "data",
    title: "Usage statistics",
    whatItIs: "A small window with four figures for a period you pick: prompts, copies in this period, never used and favorites. Below them come a chart of the copies (per day, week or month, depending on the period), the most used and never used prompts and the most used tools.",
    howTo: [
      "Switch on \"Show statistics\" in the expert menu under \"Data & maintenance\".",
      "Open Settings and click \"Usage statistics\".",
      "Pick the period: last 7 days, last 30 days, last 12 months or all time.",
      "Pick how many prompts the most used list shows: 5, 10 or 20.",
      "Click a never used prompt to find it in the library.",
    ],
    whatHappens:
      "Everything stays on this computer. The export button saves the full numbers, including daily counts and tool use, as CSV, TXT or JSON. The most used tools cover all time, but uses count only while the statistics are on.",
    settings: [],
  },
  {
    section: "data",
    title: "Data maintenance",
    whatItIs: "Data maintenance gathers housekeeping tools in the expert menu.",
    howTo: [
      "Open Expert menu → System & data → Data & maintenance.",
      "From there, open the trash, export or import the settings alone, or open \"Recent messages\".",
    ],
    whatHappens:
      "\"Recent messages\" keeps a short list of error messages that flashed by, each with its time; the copied list also names the place. Copy or clear the list from its window. The settings alone can be saved to a file and loaded again. Before a reset or a delete-everything, the app takes a backup first; if that fails, it asks whether to go on. After deleting everything, the library stays in the backup folder until you delete it there.",
    settings: [
      "Trash retention, recent messages, settings export and import: Expert menu → System & data → Data & maintenance",
    ],
  },
];
