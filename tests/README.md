# Test suites

Backend: `cargo test --lib` (logic group, its own command). JS syntax: `node --check <file>`. Everything below runs
from the project root. The browser-driven suites skip cleanly when no Chrome/Edge is
installed. Run the whole list after any UI change: `python tests/run_all.py` runs every
command of the table below (`--quick` leaves out the slow browser walks, `--filter <text>`
picks commands) and prints one line per suite, the problem lines of each failure (each next to the
probe or case label printed above it, so a failure in a long walk keeps its name), and the ten
slowest suites.

How the runner treats the machine: the node checks run in parallel, at most half the CPU cores at a
time (`JOBS`, never above 6); the Python suites run one after another. The runner sets its own priority
class to below normal (children inherit it, so a browser walk never makes the desktop lag;
`TEST_PRIORITY=normal` keeps normal priority, for a latency measurement) and starts every child
without a console window. `tests/run_all_check.py` pins the job cap and the failure summary.

Every table row names its group in the second column, so a change runs only what it can break:
`logic` (pure helpers and static source gates, plus the Rust tests), `ui` (suites that drive or parse
the windows: `tests/ui/`, `tests/layout/`, markup and stylesheet gates, headless-browser walks) and
`integration` (checks that tie the Rust side to the UI or to the CLI doc). Run one group with
`python tests/run_all.py --group <name>` (comma separated for several; `--quick` and `--filter`
combine with it); without `--group` all groups run, and the summary line prints the count per group.
Rows in group `none` are tools or known-findings reports and are never run. Add each new suite to the
table with its group; the runner refuses a row without one.

One ignored case measures the local speech recognition on real speech (`whisper_eval`): put the pinned
model files in `<dir>/models` and pairs `<name>.wav` + `<name>.txt` (names starting with `de` or `en`) in
`<dir>/clips`, then run `WHISPER_EVAL_DIR=<dir> cargo test --lib whisper_eval -- --ignored --nocapture`
(add `--release` for a usable speed). It prints the word error rate per model and language and needs no network.
A second ignored case, `whisper_eval_rig`, replays the German clips through the live path (capture format, resampler,
phrase segmenter, final passes) once per variant and prints the word error rate (case, punctuation and numbers
normalised), the final-pass time and the empty finals: `WHISPER_EVAL_VARIANTS="name:key=value,...;name2:..."` switches the
language, the voice filter, the audio window, the beam, the context, the pause and cap of a phrase and the resampler
(keys in the comment at the top of the rig); `WHISPER_EVAL_MODELS` and `WHISPER_EVAL_ONLY` narrow the run.

The Rust cases that write the real clipboard (a copy through `put_formatted`, `put_text_and_html` or the CLI
`copy` command) are `#[ignore]`d with a reason, so a host `cargo test --lib` never replaces the user's clipboard.
Run them on the VM with `cargo test --lib -- --ignored`. The check `every_real_clipboard_test_is_ignored`
fails a test that takes `CLIPBOARD_TEST_LOCK` without the attribute.

`cargo test` and `cargo clippy` create `src-tauri/target/debug/` (~4 GB). Delete it as
soon as the run has been evaluated; only `target/release/` ships.

The Rust test process runs in a sandbox (`src-tauri/src/test_env.rs`): `APPDATA`, `LOCALAPPDATA`
and the temp folder point at a per-pid folder that is removed on exit, so a run never touches
the real data folder or error log and two runs at once never share scratch files. Tests that
sweep the temp folder take their own root (`sweep_test_root`).

## The suites

| Command | Group | What it guards |
| --- | --- | --- |
| Rust via `cargo test --lib` in `src-tauri/`, file `src-tauri/src/tests/whisper_gpu.rs` | logic | Dedicated-memory threshold, missing and software adapters, worker failure suppression, adapter matching, reply and exit polling, and headless host decisions with `cargo test --lib whisper_gpu -- --nocapture`. |
| `node tests/i18n_check.js` | logic | Key parity across all UI languages, substitution tokens matching `en`, keys used in `ui/` that do not exist, strings nothing references (UI code, backend sources and the runtime-built key families are scanned; the exceptions live in `tests/i18n_keep.json`, each with its reason), the same key and token parity for the compact strings in `ui/i18n/float.js`, and one language file per code in `LANGS`. Every window loads texts through `compactTexts` or `fullTexts` from `ui/i18n.js`; the tray is fed by the backend. Every static `data-i18n` fallback text in `ui/*.html` matches its `en` string (keys containing `{app}` excepted). |
| `node tests/hardcoded_text_check.js` | logic | No literal user-facing text bypasses the dictionaries: `ui/*.html` text nodes without `data-i18n`/`data-brand` and `title`/`placeholder`/`aria-label`/`alt` attributes without their `data-i18n-*` twin, and in `ui/*.js` every string literal assigned to a text sink (`textContent`, `title`, `placeholder`, `aria-label`, `alt`, `label`, `innerHTML`), passed to `toast()`/`confirmDialog()`/`infoDialog()`/`alert()`, or set as a message/label/tip property. Keys, ids, comparisons and `t()` arguments are cut out first. Technical leftovers (a language's own name, the copyright line, a color notation) sit in the test's `ALLOW` list with a reason, `help.js` is exempt (its EN and DE articles are the text), and the snip overlay's pre-load seed texts must equal the real `en`/`de` strings. A stale `ALLOW` entry fails too. |
| `python tests/run_all_check.py` | logic | The runner itself: parallel jobs stay at half the cores or below, and a failure summary keeps the label of the failing probe even when hundreds of passing probes sit above and below it; a README table without any suite row stops the runner instead of running zero suites. |
| `python tests/smoke_harness_check.py` | logic | The smoke harness's Chrome call (`tests/ui/smoke/harness.py`), with `subprocess.run` stubbed: a hang gets one retry, a second hang returns an empty dump (one "no probe result") instead of raising, a finished page runs once, an early dump without the verdict marker is retried. |
| `node tests/ui_ranges_check.js` | integration | `src-tauri/src/ui_ranges.rs` (the slider ranges the backend clamps stored and imported expert values to) equals what `tools/gen_ui_ranges.js` produces from `EXPERT_VALUES` in `ui/expertConfig.js`. Fails after a `min`/`max`/`stops` edit or a added or removed value until the generator is re-run. |
| `node tests/terms_check.js` | integration | One term per thing: no second name for the floating button in German or English (no `schwebender Button`, bare `Knopf`, `Pill`, `floating tile`), and the two capture actions (`recAsTile`, `snipKeepBtn`) name the tile in every language, never a button. Tr, zh and ja never carry the Latin word "Prompt" except the keys on the per-language allowlist in the file; a new use or a stale allowance fails. |
| `node tools/gen_help_md.js --check` | logic | One source for the help: `docs/help.md` (English, then German) equals what `tools/gen_help_md.js` writes from `HELP_CONTENT` (`ui/help.js`, articles in `ui/helpContentEn.js` and `ui/helpContentDe.js`). Fails after a help edit until the generator is re-run. |
| `node tests/release_notes_check.js` | logic | One source for what's new: the newest versioned section of `docs/release-notes.md` equals the `package.json` version, an `Unreleased` section only sits on top, and the generated block of `CHANGELOG.md` equals what `tools/gen_changelog.js` builds from the first notes section. |
| `node tests/voice_check.js` | logic | `applyVoiceCommands()`: punctuation attaches to the previous word with no leading space, auto-capitalization, spoken command words resolve per language. |
| `node tests/search_check.js` | logic | `parseSearchQuery()`: `tag:`/`var:` search terms (and their negated forms) are pulled out of a query correctly, everything else is left untouched. |
| `node tests/varpreview_check.js` | logic | `varPreview()` (`ui/floatShared.js`): a placeholder in a preview reads `[name]` (name before an equals sign or a bar, a reserved name without its slash fence), plain text and an empty fence stay as typed, `needsMainWindowCopy()` (the pill and folder hand-off test) is true for a placeholder, a reserved token or a token in a rotation entry and false for a literal double brace, and `VAR_RE` has one source: `ui/floatShared.js`, imported by `ui/promptVars.js`. |
| `node tests/md_fence_check.js` | logic | `renderMarkdown()` (`ui/markdown.js`), real file in a node vm: a fence of four or more marks is closed only by a fence at least as long, so an inner three-mark fence stays code; a plain three-mark fence and a longer closing fence still close. |
| `node tests/md_plain_check.js` | logic | `mdPlain()` (`ui/floatShared.js`): the quick launcher's one-line preview drops headings, quotes, list and task marks, fences, rules and table separators, keeps the words of links, images, bold, italic, strike and inline code, and leaves snake_case names, spaced stars and placeholder tokens alone. |
| `node tests/copy_gate_check.js` | logic | `copyGate()` / `readCopyPrefs()` (`ui/floatShared.js`, the click gate of a pill and a folder member): stamps are taken before the await, so a click during an in-flight copy is the double-click paste; the cooldown holds; a failed copy rolls back; a hand-off to the main window keeps the cooldown but never arms the paste window; ids do not share stamps. |
| `node tests/help_paths_check.js` | logic | Every `Expert menu → <tab> → <group>` / `Expertenmenü → ...` path quoted in the help articles (`ui/helpContentEn.js`, `ui/helpContentDe.js`) names a real tab and a real group of that tab, with the label the menu shows in that language (tabs and groups read from `EXPERT_TABS` in `ui/expertConfig.js` and the strings in `ui/i18n/*.js`). A group heading with no string in `ui/i18n/*.js` yet uses its agreed wording from the test's `PENDING` list until the string exists. Also the help areas: every article's area is in `HELP_SECTIONS` (`ui/helpView.js`), EN and DE agree at every index, areas come in order each as one run, an article that quotes expert-menu paths names its own tab in one of them (System and Data both name the System & data tab), and the area headings of `docs/help.md` (EN `##`, DE `###`) equal the area labels. Also every label quoted in the help (DE „…“, EN “…” or "...") must equal a UI string of that language (trailing `…` / `:` and a capital first letter ignored, `{n}` matches any text) or a help article title; quotes that are no labels sit in the test's `NOT_LABELS` list with a reason. |
| `node tests/help_style_check.js` | logic | Help sentences stay short: one sentence per step (≤160 characters), prose sentences ≤220 characters, no nested parentheses. |
| `node tests/video_help_check.js` | logic | The video editor help marks control names as `[[Name]]`: `appendHelpText` (`ui/videoCore.js`) builds a `.ve-help-ui` span per mark and plain text nodes for the rest, never parsing the text as HTML (markup in a string stays literal); every language's help bodies close every mark, keep about the English count and leave no quoted control name behind. |
| `python tests/error_msg_check.py` | integration | Every error string the Rust side returns (`Err("...")`, `format!`, `ok_or`, `map_err` literals in `src-tauri/src/*.rs`, test modules excluded) is either a key of `ERROR_MSG_KEYS` in `ui/errors.js` (templated strings with `{}` match any value) with an `en` string, or sits in the test's `ALLOW` list with the reason it never shows as text. `errMessage` (shared by the main window and the satellite windows, each with its own `t`) shows the generic `errUnexpected` text for anything unmapped; `errText` also keeps the raw string in the error log. The same test fails when a raw `String(err)` / `err.message` is passed to a toast, `showError`, `infoDialog` or a `textContent` in any `ui/*.js` (the `RAW_OK` list holds allowed exceptions with a reason). |
| `node tests/eta_check.js` | logic | `makeEtaEstimator()`/`formatEta()`: nothing shows before `minPct`/`minSecs`, a mid-run pause does not skew the average rate, and the seconds/minutes/over-an-hour wording tiers land where expected. |
| `node tests/serial_invoke_check.js` | logic | `serialInvoke()` / `orderedInvoke()` (`ui/floatShared.js`): calls under one key reach the backend in the order they were made even when an earlier one is slower, a failed call neither hides its error nor stops the chain, other keys and commands outside the table run at once, and a rotation peek waits only for the commit of its own prompt. |
| `node tests/capability_check.js` | integration | Per-window command permissions: each satellite page (script plus every module it imports, unused declarations dropped) is mapped to the exact commands it invokes. `src-tauri/capabilities/` must hold one file per window group with exactly those `allow-*` entries plus the window and event permissions, the main window must allow every command in the `generate_handler!` list, `build.rs` must build the app manifest from that list, and a command name the test cannot resolve statically fails it. `CAP_LIST=1` prints each page's commands, `CAP_SHAKEN=1` the ones dropped as unused. |
| `node tests/export_name_check.js` | logic | `exportNameIsValid()` (`ui/exportName.js`): a plain or dotted name and a bare `..` inside a longer name pass, while empty/blank, a lone `.`/`..`, a Windows-reserved character or control character, a trailing dot, and a reserved device name (with or without a following segment) are refused. |
| `node tests/ink_check.js` | logic | `applyFloatTheme()`'s readable-ink rule: the black/white split follows `autoInk` from a `theme-changed` event and from one `ink_prefs()` fetch at load, not the old fixed 0.179 cutoff; a table over every shipped tile colour under the module default (threshold 25 %: black where black reads better, white with the halo just past the crossover, white without a halo on a dark colour). |
| `node tests/fmt_num_check.js` | logic | `fmtNum()`, `fmtBytes()` and `fmtSizeCompact()` (`ui/floatShared.js`) write a number the way the UI language does ("572,2 MB" in German and Polish, "572.2 MB" in English, unknown language code falls back to English) with the same tiers and units as before, and every `fmtBytes` call in `ui/` passes its window's language. |
| `node tests/journal_sort_check.js` | logic | The copy history sort field (`ui/journalSort.js`, real module): the four entries and their labels, the saved value mapping (old `recent` and unknown values read as newest first), only the grouped entry asks for one row per prompt, and each entry puts the rows in the right order. |
| `node tests/time_fmt_check.js` | logic | Readable dates (`ui/timeFmt.js`, real module, locale and now pinned): the copy history reads today relative ("vor 5 Min."), this year as day, month name and time ("15. Juni, 17:08") and older years with the four-digit year, in English and German; the backup cards name yesterday, today and tomorrow ("heute 22:37") and never show seconds. |
| `node tests/video_overlay_time_check.js` | logic | The live video-overlay preview computes footage time using the real timeline helpers, with a cut and a speed change before the overlay. |
| `node tests/video_graph_check.js` | logic | The editor sends typed operations, source dimensions, audio controls and any keyboard events needed for a key overlay. The Rust corpus test checks the resulting video and audio filter graphs byte for byte. |
| `node tests/markdown_check.js` | logic | The Markdown preview (`ui/markdown.js`, real file in a node vm): `mdEsc`, `hlCode` per language and with character entities at the boundaries, `renderMarkdown` headings, lists, quotes, rules, fences and inline marks, no live `href` or `src` for any link, image or raw html target, the cut at `MD_MAX_CHARS`, `detectCodeLang` and `hasMarkdownSyntax`. An underscore inside a word (`snake_case`, `{?first_name}`) stays literal. |
| `node tests/settings_search_check.js` | logic | Settings search (`ui/settingsSearch.js`, real file in a node vm over the real English texts and tip list): `i18nHit` in the active language or English, `settingHit` through a setting's tip, `settingsDirectoryHit` with its `when` and gate conditions, `settingsDirectoryTarget`, and every `SETTINGS_DIRECTORY` entry has unique key, valid area, real label and tip texts, a real gate and a target in the markup. |
| `node tests/prompt_vars_check.js` | logic | Prompt placeholders (`ui/promptVars.js`, real file in a node vm over the real `VAR_RE`): `extractVars`, `fillVars`, `hasEmptyVarToken`, `parseVar` with and without choice lists, the reserved `@names` (date helpers, ISO week, `dayShift` over clock changes, the persistent counter and its wrap), `varTokens` / `dialogTokens`, `resolveVarsList` (cancel, shared counter, clipboard cap) and the remembered value store. |
| `node tests/errors_check.js` | logic | Backend error texts (`ui/errors.js`, real module): `errMessage` maps known strings and templated sentences (`{n}` / `{m}` slots, literal fill, anchoring, longest key first), gives the generic text and never the raw string for anything unmapped, every exact key resolves to its own text, and `errMessageLogged` logs only unmapped strings and never throws. |
| `node tests/theme_check.js` | logic | Themes (`ui/theme.js`, real file in a node vm): `cssColorToHex`, custom theme lookup, `themeBase` (retired and unknown bases), `applyThemeVars` / `applyTheme` (inline overrides, derived glow and chevron), `loadPalette` fallbacks, and the stylesheet agrees with the lists: every token and built-in theme has a rule and each baked select chevron matches `selectChevronVar` of that theme's muted colour. |
| `node tests/fonts_check.js` | logic | The font catalog (`ui/fonts.js`, real module import): exactly six fonts, every font an older version stored (the twenty old keys and plain names such as "Segoe UI") maps to the closest kept one, empty and unknown values map to nothing, and the alias table equals the one in `src-tauri/src/fonts.rs`. |
| `node tests/theme_derive_check.js` | logic | The custom-theme palette derived from a background and an accent (`ui/themeDerive.js`, real module import): the keys are exactly the stored ones, and on eighteen background/accent pairs (ten ordinary, the rest extremes such as black, white and middle greys) every derived text colour reads at 4.5:1 or better on the background and both panel colours, and the text on the accent reads on the accent. |
| `node tests/snip_draw_check.js` | logic | Screenshot editor drawing (`ui/snipDraw.js`, real module over a recording canvas context): `snipEditNormRect`, spotlight and crop-dim bands, pen smoothing, arrow head geometry (short and zero drags), rect and ellipse insets, text backgrounds, step marker, marker layer reuse, pixelate block sizes and tool dispatch. |
| `node tests/library_search_check.js` | logic | Library search scoring (`ui/library*.js`, real source spans in a node vm next to the real `promptVars.js` and `search.js`): `computeLibSearchScore` tiers and field weights, the matched rotation entry, `-word` exclusions, `tag:` / `var:` conditions, the typo-tolerant tier, the picture-text last resort, caches that never serve a stale answer, and `editDistWithin` / `fuzzyTokens` / `fuzzyWordHit`. A picture-text hit counts with the typo tier off as well. |
| `node tests/float_shared_check.js` | logic | The small pure helpers of `ui/floatShared.js` that no other check reaches (real module import): copy-text size level and `applyCopySizeLevel`, the video format list and select fill, `pasteFailText`, `fileUri` (spaces, `?`, `#`, `%`, network paths), `ffmpegDownloadPct`, `a11yProgressText`, `copyTextChecked`, `hexLuminance` / `inkFor` / `contrastTextColor` at the crossover, `resolveLang`, and the `makeHoldOrTapToggle` state machine (tap locks, hold releases, repeat and reset). |
| `node tests/copy_text_result_check.js` | logic | Source scan over every `ui/*.js`: a `copy_text` call outside `copyTextChecked` (allowlist: `floatShared.js`, `snip.js` which checks the boolean itself) and a chain clipboard push without an `ok === false` branch drop the false answer of a held clipboard silently. |
| `node tests/hotkeys_check.js` | logic | Hotkey helpers (`ui/hotkeys.js`, real source in a node vm with stubbed imports): `accelFromEvent` (modifier order, bare keys and lone modifiers refused, arrows, space, the plus key as `Equal` / `NumpadAdd`), `prettyAccel`, `accelKey` aliases, `hotkeyOwner` and its slot skips, `hotkeyMessage`, the commit paths (`set_hotkey`, prompt hotkey check-then-save, a refused or empty answer), the staged editor hotkey and the capture switch. |
| `node tests/recent_searches_check.js` | logic | Recent and pinned searches (`ui/recentSearches.js`, real source in a node vm with stubbed core): minimum length, case-insensitive dedupe, newest first, the `searchListMax` cap, the switch, broken stored data, the one-time merge of the older per-field lists, pinned entries (normalised tags, twin = same query + tag set, cap of ten), a pin hiding its recent twin, and unpin back to the recents. |
| `node tests/video_ops_check.js` | logic | Video editor decisions and interactions against a fake editor state, including stream-copy eligibility, clip placement, overlay stacking and export cancellation. |
| `node tests/video_overlay_style_check.js` | ui | `.ve-live-video` in `ui/styles/video.css` uses `object-fit: contain` (matching the export filter's `force_original_aspect_ratio=decrease` + black pad), not `fill`, while `.ve-live-image` keeps `fill` since its own export filter has no aspect-preserving step. |
| `node tests/video_export_request_check.js` | logic | The whole-millisecond fields of the video export request (`total_ms`, and the `durationMs` of the size estimate and the disk-space check) stay integers when a tempo change makes the output length fractional; a float would be refused by the backend and abort the export. Runs the real extracted source of `startExport`'s length line and the timeline helpers. |
| `node tests/video_export_cancel_check.js` | logic | Video editor Stop (`ui/videoExport.js`, real extracted source): a Stop clicked during the disk-space question, the clip temp name or the export-folder picker ends the run as a cancel (no export started, no failure toast, cancelled wording even when the picker is dismissed); a Stop with nothing running is ignored and does not cancel the next export; a Stop during the export reaches the backend; a stale backend Stop is cleared by its own awaited call before the export is sent, and a Stop that arrives during that call ends the run as a cancel. |
| `node tests/snip_crop_check.js` | logic | `snipEditResizeCropRect()` (screenshot editor crop box): a shift-drag of a top corner keeps the aspect ratio and the opposite edges where they are, including the flipped case. Runs the real extracted source. |
| `node tests/snip_text_style_check.js` | logic | Screenshot editor text styling (`ui/snipEditor.js`), real extracted source: a blur into the tool panel or onto the text tool button keeps new text open; size, colour, background and outline restyle the input and apply to the typed or selected text, each change one undo record (same field within 800 ms coalesced), undo and redo restore all four; the text tool keeps an open edit on entry. |
| `node tests/snip_handles_check.js` | logic | Screenshot editor handles (`ui/snipEditor.js`), real extracted source: `snipEditHandleBoxes` puts the crop and rect/ellipse handles fully outside the frame and touching it at scale 1 and 1.5 (also on an image border), line and arrow end points stay centred, and the shared press `snipEditStartHandleDrag` starts the matching drag kind for each of the eight handle names and both end points; the crop tool's hint line shows until the first drag and comes back after a reset. |
| `node tests/expert_only_changed_check.js` | logic | Expert menu "only changed" filter: a row reset while the filter is on stays shown until the view changes (`keepChangedRow()` driven through change, reset, filter off/on), `renderExpert()` filters rows and flags through it, and every view change (filter toggle, expert open, leave, search input, jump to a setting) clears the set. Runs the real extracted source. |
| `node tests/update_switch_check.js` | logic | The automatic update check is one switch: no interval list on the settings page, no UI code or expert row naming the old interval value, the switch label reads "Check for updates automatically" (German "Automatisch nach Updates suchen"). The fixed daily loop is pinned by the cargo update tests. |
| `node tests/blur_grace_check.js` | logic | Every window script with a `BLUR_GRACE_MS` blur handler (launcher, placeholder window, tray) also has the `else setTimeout(` re-check branch, so a blur during the show hand-off is deferred instead of dropped. |
| `node tests/ui/recbar_reset_check.js` | ui | The recording bar page (`ui/recbar.js`, real file in a node vm, scripted backend) outlives a recording because its window is only hidden: after Stop, the `rec-bar-reset` event sent by `show_rec_bar` re-arms the buttons, the timer and the poll for the second and third recording. |
| `node tests/ui/recbar_lang_check.js` | ui | The recording bar (`ui/recbar.js`, a hidden-never-closed window) follows a UI language switch: the real file runs in a node vm against a scripted backend, a `language-changed` event makes its button titles and aria-labels (stop, pause, audio, target switch) the new language straight away, and back again. |
| `node tests/ui/recbar_scale_check.js` | ui | The recording bar grows with the screen it sits on (`ui/recbar.js`, `recBarScale` in `ui/floatShared.js`, real files in a node vm): 1.25 per 1080 logical px of work area height, clamped to 1.15 .. 1.8, written as `--bar-scale` on the root; the factor is re-read on a resize event and on the poll (bar dragged to another screen) and the window is asked for the content plus the scaled margin. Also pins the style sheet: base button sizes times the smallest factor reach 36 px and the bar has no fixed pixel height. |
| `node tests/ui/camera_lang_check.js` | ui | The camera window (`ui/camera.js`, open while the language can be switched in the main window) follows a `language-changed` event: labels, start button, button names, the silent-take option and the no-camera notice are the new language straight away. Real file in a node vm against a scripted backend. |
| `node tests/ui/camera_ready_check.js` | ui | The camera window (`ui/camera.js`, real file in a node vm, scripted backend) opens its first preview only after the saved settings arrived, also when the 1.5 s fallback stands in for a missed permission event and the settings read is slower than that. |
| `node tests/ui/camera_pause_check.js` | ui | The camera window clock (`ui/camera.js`, real file in a node vm, fake recorder and hand-driven clock) leaves paused time out: start, 2 s, pause 3 s, resume 1 s shows 00:03; a second pause adds up and a new take starts at zero. Also covers the pure `takeElapsedMs` in `ui/floatShared.js`. |
| `node tests/ui/camera_close_finish_check.js` | ui | Camera window, real file in a node vm: a close pressed during the finish of a take waits for it, but keeps the window open when the finish failed so the error can be read. |
| `node tests/ui/camera_start_error_check.js` | ui | Camera window (`ui/camera.js`, real file in a node vm): a recorder that cannot be built or started rolls the start back and shows the reason in the status strip instead of returning to idle silently. |
| `node tests/ui/bgops_order_check.js` | ui | Background jobs badge (`ui/bgOps.js`, real extracted source): when two `list_bg_ops` answers arrive out of order, the older one never overwrites the newer, so the badge does not keep a finished job. |
| `node tests/ui/elevated_scan_stale_check.js` | ui | Elevated language scan (`ui/dictation.js`): a result that arrives after the dialog was closed is still kept, since the backend deletes the result file on the first read. |
| `node tests/ui/expert_flag_defaults_check.js` | ui | Expert flag defaults (`ui/expertConfig.js`): a flag the backend treats as on when unset (`colorPicker`) sits in `FLAG_LABELS` (default on), not `OPT_FLAG_LABELS`. |
| `node tests/ui/editor_md_hidden_check.js` | ui | Editor (`ui/editor.js`, real extracted source): the length counter and the Markdown preview timer test the wrapper that is really hidden (`modal.mdWrap`), so image and file prompts keep the counter off. |
| `node tests/ui/duplicate_prompt_check.js` | ui | Editor `duplicatePrompt` (real extracted source): a duplicate opens a create dialog with a create heading, and an image or file entry opens in its own create mode. |
| `node tests/ui/library_guards_check.js` | ui | Library, editor and view guards (real extracted source of `ui/library*.js` and `ui/views.js` in node vms): a single-row change keeps the paged rows and the scroll position (`renderLibrary({ keepPlace })`), the panel opens its two reads in parallel, a batch delete leaves the batch bar in the state of an empty selection, a trash call and a view delete ignore a second click, a delete of an already trashed prompt closes the editor and refreshes like a success, and a busy clipboard in a library copy reaches the user. |
| `node tests/ui/backup_trash_guards_check.js` | ui | Backup, storage, statistics and trash in-flight guards (real extracted source of `ui/backups.js` and `ui/management.js` in node vms): a backup restore ignores a second start while one runs and can be retried after a failure, a failed content load reports false so the next open retries, a forced storage walk is not started twice, a stale `usage_stats` answer never paints over a newer one, and a trash restore or purge ignores a second click. |
| `node tests/ui/number_field_input_check.js` | ui | `numberField` (`ui/floatShared.js`, real module): Shift+wheel (deltaX only) steps in the wheel's direction, and a second pointerdown on a stepper leaves no orphaned hold timer. |
| `node tests/shared_helpers_check.js` | logic | The helpers the windows share instead of copies: `runFfmpegDownload` (`ui/floatShared.js`, scripted backend: progress text, cancel on a second click, a cancel is no error, state restored), `hexToRgb` (null on bad input) and the shortcuts overlay rows and focus hand-back (`ui/shortcuts.js`). |
| `node tests/ui/tray_launcher_handoff_check.js` | integration | The tray filter row to quick launcher hand-off (`ui/tray.js`, `ui/launcher.js`, real files in node vms against a model of the focus and the backend): keys typed every 7 to 200 ms while the launcher page is still loading arrive exactly once and in order, the launcher puts the passed-on text in front of keys it received itself, the field is capped at 200 characters, and the tray window closes afterwards. `HANDOFF_MODEL=old` replays the earlier backend that focused the launcher before its page existed. The default model also reads the Rust sources (`src-tauri/src/*.rs`) and `launcher.html`: a hand-off build that still passes `.focused(true)` makes the hidden launcher steal the focus from the tray, and a launcher field without `maxlength` is not capped for typed keys. |
| `node tests/ui/stub_tray_text_check.js` | integration | The shot stub's tray menu texts equal the Rust tray label tables in every language. |
| `node tests/replace_fill_check.js` | logic | Every `.replace("{key}", value)` template fill in `ui/*.js` passes a replacer function (or a value that cannot hold user text: literal, number, `String()`, `t()`, `fmt*()`), so a name or path with `$&` shows literally. |
| `node tests/vault_relock_check.js` | logic | Confidential prompts and the vault timeout, real extracted source (`ui/views.js` relock timer, `ui/library*.js` copy): the refetch is timed for the key's expiry and a shorter timeout moves it forward; a copy asks the backend first and goes the locked way once the key is gone. The smoke walk covers the same end to end with the stub's expiring vault (`__SECRET_EXPIRES_MS__`). |
| `node tests/snip_edit_ops_check.js` | logic | Screenshot editor (`ui/snipEditor.js`), real extracted source: replacing or discarding a crop/spotlight only shifts the undo floor for an entry below it, a key typed in a text field inside the editor never switches tools (a focused toggle or slider does not swallow them), a merged nudge ends the redo branch, Ctrl+Arrow moves only the end point of a line or arrow and the hint under the image offers only what works on the nudged kind, the cropped export draws from the undimmed base, and a resize keeps its own snapshot so undo and redo never bring a later marker back. |
| `node tests/manager_handoff_check.js` | logic | Media manager handoff (`ui/capture.js`, `ui/recordingTools.js`): the main window's `manager-open-file` and `manager-export` handlers read no path, folder or names from the event payload and pull them with `take_manager_open_file` / `take_manager_export`. |
| `node tests/rec_handoff_check.js` | logic | Recording result dialog (`ui/capture.js`), real extracted source: a second result arriving over an undecided take saves the earlier one like a plain Save once its running work ended (never orphaned) together with its own extra parts (take key), and leaves a decided, closed or meanwhile-closed take alone; it waits for a running Save, Save as, Copy or Edit first; a Save, Save as, Edit or Copy that finishes after the next take opened never adopts into, marks or closes the new dialog and finishes only its own take's parts. |
| `node tests/batch_export_reentry_check.js` | logic | Media manager batch export dialog (`ui/recordingTools.js`), real extracted source: a second export asked for while the dialog waits ends the first and leaves exactly one set of Start/Cancel listeners; a folder picked in the replaced dialog does not show in the new one. |
| `node tests/voice_stop_race_check.js` | logic | Dictation stop (`ui/dictation.js`), real extracted source: a stop pressed before voice_start returned its id, also after a first partial flipped the state to listening, stops the session when the id arrives; a `voice-whisper-ram:<GB>` error toast names the GB the code carries. |
| `node tests/snip_image_check.js` | logic | Screenshot editor image helpers (`ui/snipImage.js`, fake canvas, bitmap and worker): header form of the text parameters (kebab-case names, percent-encoded values, empty ones left out), the png encode goes through the worker (snapshot taken at the call, bitmap closed afterwards, one shared worker that ends when idle) and falls back to `toBlob` when the browser has no worker, the worker answers with an error or crashes; a refused snapshot or an empty encode rejects. |
| `node tests/snip_close_race_check.js` | logic | Screenshot editor close question (`ui/snipEditor.js`), real extracted source: a capture arriving while the user's own Save / Don't save / Cancel question is open joins that run as a replacing close (the old edited image never reaches the clipboard after the new shot), Cancel stays a cancel, and the flag does not leak into the next close; a new session drops a stale run (the next close asks again), and an old run finishing later leaves a newer run and its flag alone. |
| `node tests/snip_ctx_layer_check.js` | ui | The screenshot editor's right-click shape menu (`.ctx.snip-ctx-pop`) has a z-index above the editor overlay and `ui/snipEditor.js` gives the menu that class. |
| `node tests/ui/snip_pick_check.js` | ui | Pure helpers of the screenshot overlay (`ui/snip.js`), real extracted source: `pickWindow` hits the top window's frame (a title bar point never falls through to the window behind), `snipErrorText` maps a backend error to the overlay text the same way for the region drag and the window click. |
| `node tests/ui/folder_blur_open_check.js` | ui | Folder window (`ui/folder.js`), real extracted source: a blur that arrives while the popover still waits for its backend box closes it (and collapses the window) once the box arrived. |
| `node tests/ui/ctx_double_edit_check.js` | ui | Main grid, real extracted code: a quick second right-click on the same tile opens the editor; a slow one or another tile opens the menu. |
| `node tests/ui/folder_member_menu_check.js` | ui | Folder window, real extracted handler: pressing a member tile closes an open member menu. |
| `node tests/ui/tile_image_paint_check.js` | ui | Grid image-arrival repaint (`scheduleImagePaint` in `ui/tiles.js`, real extracted source, fake DOM): 20 arrivals inside one window paint at most twice, a paint looks prompts up by id, and the grid is refitted only when a tile (not a library or history row) was replaced. |
| `node tests/ui/snip_cancel_check.js` | ui | Screenshot editor (`ui/snipEditor.js`, real extracted source, fake canvas): the live clipboard copy encodes the canvas to a png blob and sends that blob as raw bytes; an edit or the close that arrives during the encode drops that result, so a live copy never lands after the copy made on close. A `pointercancel` drops the half-drawn shape (no op added), leaves a shape that was being moved at its original geometry, and still ends a pan. |
| `node tests/ui/snip_lang_check.js` | ui | The screenshot overlay (`ui/snip.js`, a hidden-never-closed window) follows a UI language switch: the real file runs in a node vm against a scripted backend, a `language-changed` event between two sessions makes the second session's hint the new language. |
| `node tests/ui/lang_install_poll_check.js` | ui | `pollLangInstall()` / `closeLangsModal()` (`ui/dictation.js`, real extracted source, fake timers): an `install_result` answer that lands after the language dialog was closed (and optionally reopened) is still handled: row no longer busy, capability list refreshed, no poller left armed. A poll that hits its limit refreshes the language lists and is polled again on the next open, so a late result is not lost. |
| `node tests/ui/lang_row_layout_check.js` | ui | Language pack dialog (`ui/dictation.js`, real extracted source in a vm): the speech dialog hides its hint (no raw key), the OCR dialog keeps it; a not-installed row has no status text or chip and its download button is the last cell on the right, an installed row keeps the "Installed" chip. |
| `node tests/ui/voice_hotkey_late_check.js` | ui | The voice hotkey buffer (`ui/dictation.js`, real extracted source, fake timers): a session that stops with a live partial in its buffer holds the delivery, the final text for that phrase takes the partial's place and goes out once; without a final the grace timer sends the buffer once; a late final with nothing held is delivered as it is. |
| `node tests/ui/rotation_arm_vars_check.js` | ui | Auto-advancing prompt with placeholders (`ui/library*.js` copyResolved, `ui/promptVars.js` resolveVarsList, real extracted source): every entry is filled from one dialog and handed to `rotation_arm_session` without a commit; a refused arm falls back to peek, copy and commit; a cancelled dialog arms nothing; without Auto no session is armed. |
| `node tests/ui/main_window_fixes_check.js` | ui | Main-window fixes, real extracted source in a node vm: the Escape and Tab dispatchers (`ui/main.js`) list the global search, the theme editor, the background-jobs popover and the base-z dialogs (import, folder import, batch export, video cleanup, error log, OCR) with the right close action; a grid or library selection keeps its hands off Escape while another dialog is open; "Add to layout" skips a folder's cell; a burst of media-meta backfill answers repaints the library once and not while it is closed. Toast timer: a hovered toast stays up without limit and resumes with its remaining time (at least the resume minimum) on leave, window blur or a hidden page; only a window drag pause is capped; an action toast defaults to 20 s. `UI_CHECK_DIR` points it at another copy of `ui/`. The sections sit in `main_window_fixes_grid.js`, `main_window_fixes_expert.js`, `main_window_fixes_labels.js` and `main_window_fixes_flows.js` over the shared `main_window_fixes_lib.js`; the entry file runs them in order. |
| `node tests/ui/keyboard_race_fixes_check.js` | ui | Keyboard and race fixes, real extracted source in a node vm: a locked prompt goes through the vault gate before chaining; the compare view unlocks a locked vault and retries once; a pending fill-in window belongs to its prompt id; a slow `editPrompt`, secret toggle or history load cannot overwrite a newer one; the grid render guard drops a stale render; folder members copy from the keyboard, folder cells join the arrow-key ring, the Menu key and Shift+F10 open the tile menu; the tag suggestion list takes arrow keys and Enter; the volume popup shows on focus; Escape returns focus to the opener of about, duplicates, trash and help; hidden-window notices share one listener. `UI_CHECK_DIR` points it at another copy of `ui/`. |
| `node tests/ui/manager_discard_check.js` | ui | Media manager discard and restore (`ui/manager.js`, real extracted source in a node vm, fake backend and toast spy): the undo of a partial discard asks to restore only the files that really moved, and no restore failure notice follows; a double click on a per-row restore sends one call. |
| `node tests/ui/small_ui_fixes_check.js` | ui | Small fixes, real extracted source in a node vm: a right or middle click neither picks an entry of the themed select list nor opens it; a lone modifier in hotkey capture shows no error and Ctrl+Delete or Ctrl+Backspace binds instead of clearing; hotkey labels translate Alt, Space, arrows, Home and End; the editor shortcut overview lists ESC and not Enter on its close row; tag suggestions entered with nothing highlighted start at the end the arrow points to; the library paging counter follows a batch delete; the folder grid is drawn after its popover is shown; the lightbox zoom lands on exactly 1 after equal notches in and out. `UI_CHECK_DIR` points it at another copy of `ui/`. |
| `node tests/ui/native_ctx_text_check.js` | ui | The window-wide right-click block (`blockNativeContextMenu` in `ui/floatShared.js`, real function in a node vm) lets a text field keep the native menu and blocks a tile or any other target; main, folder and snip windows all use it. |
| `node tests/ui/uimain_fixes_check.js` | ui | Main-window fixes, real extracted source in a node vm: a shifted or AltGr key is recorded as its unshifted key name for a hotkey; a recovered crash draft opens with the stored prompt as its baseline (closing it asks); text dropped on the window opens the create dialog and leaves the composer text alone; an image repaint skipped during a drag runs after it; the arrow-key walk skips a placed prompt that is not drawn; the fixed placeholder values list follows its gate. `UI_CHECK_DIR` points it at another copy of `ui/`. |
| `node tests/ui/satellite_fixes_check.js` | ui | Satellite-window fixes (video editor, recording tools, variables window), real extracted source in a node vm: a batch export gives two sources that map to the same output name distinct numbered names. `UI_CHECK_DIR` points it at another copy of `ui/`. |
| `node tests/ui/chain_editor_search_fixes_check.js` | ui | Small fixes in the chain, editor, theme, video, expert-menu, journal and global-search scripts, real extracted source in a node vm: only the newest chain clipboard write commits rotation pointers and reports an error, and an empty chain cancels an in-flight one; global search keeps file-only matches out of prompts, searches the help tip and its own picture-text hits; the history search reads variants, tags and notes. `UI_CHECK_DIR` points it at another copy of `ui/`. |
| `node tests/ui/store_synced_check.js` | ui | The `store-synced` listener (`ui/main.js`, real extracted source): the main window refetches the state and redraws the grid, and redraws the library too when it is open, so a prompt the folder sync imported is never shown stale. |
| `python tests/font_floor_check.py` | ui | No `font-size` below 12px in any stylesheet or inline style block (a plain value, a clamp() lower bound or a rem value below 0.857), and every window stylesheet plus `ui/recoutline.html` carries a `@media (forced-colors: active)` block. |
| `python tests/text_scale_css_check.py` | ui | Text is set in rem (px / 14) in the shared, camera and small-window stylesheets: a plain px `font-size` is allowed only for tiles, folder cards and their badges, the favourite star and the pill captions, menu and badges; `main.css`, `camera.css`, `floating.css` and `snip.css` set the root size from `--text-scale`. |
| `python tests/source_hygiene.py` | logic | No tracked source file outside `tests/` carries a work-item number, an AI-tool name or an internal planning-doc filename in a comment. |
| `python tests/source_hygiene_check.py` | logic | The hygiene gate itself: in a throwaway git repo, a tracked scope file that is not valid UTF-8 or is missing on disk is reported as a violation (exit 1), never skipped. |
| `python tests/module_guard.py` | logic | The main-window modules listed in `tests/ui_sources.json`: no module assigns to an imported name, every name another module defines is imported where it is used, nothing imports `main.js`, the kernel has no import cycle, start-up hand-overs match, no unused import. Self-tests its own rules first. |
| `python tests/credits_check.py` | integration | The third-party list (`THIRD-PARTY-NOTICES.md`, the same rows as About > Third-party licenses) names exactly what ships: every crate `cargo tree` links into the Windows binary has a row with exactly its versions, no crate row is missing from that tree, every hand-maintained row (such as SQLite and FFmpeg) still has its ship proof in the sources, and every bundled resource or embedded DLL/EXE belongs to a row. |
| `python tests/no_vulkan_import.py` | logic | Reads the release executable's PE import directory to check that Windows can start the app without `vulkan-1.dll`. Skips when the release executable is missing. |
| `python tests/no_emdash.py` | logic | No em dash, en dash, horizontal bar or figure dash in `ui/i18n/*.js`, `ui/help.js`, `ui/helpContentEn.js`, `ui/helpContentDe.js`, `docs/help.md`, `README.md` or any `ui/*.js`/`ui/*.html` file's visible text (comments excluded), no ' -- ' inside a Rust or UI string literal, and no dash character in `src-tauri/installer.nsi` or `src-tauri/nsis-languages/*.nsh`. Known-good exceptions live in its `EXCEPTIONS` list with a reason each. |
| `python tests/flag_polarity.py` | ui | Every `flag-<key>` / `noflag-<key>` class in a stylesheet or in markup belongs to the registry its prefix implies. |
| `python tests/tooltip_check.py` | ui | No icon-only control without a tooltip or an accessible name, in every `ui/*.html` window. A control named only after load counts when the code shows it statically (a bound element or `$("id")` given `.title` or an aria-label, a for-of loop over id lists, an empty labelled child whose text the code sets); any other runtime naming fails. |
| `python tests/a11y_check.py` | ui | Over the eleven windows (camera and manager included): no icon-only control without a name, every value-bearing control (trim handles, volume sliders, background-jobs percent) wired to `aria-valuenow`, one visible live region per window (plus at most one sr-only announcer), every static `role="dialog"`/`"menu"` element of `index.html` and `video.html` and every JS-built menu/dialog popover reached by a `trapTabWithin(...)` call (directly, through a bound variable or field, or the stacked-dialog loop), every window's stylesheets covered by a `prefers-reduced-motion` block. A manual Windows Narrator pass over the video editor is still needed on top of this. |
| `python tests/shortcut_check.py` | logic | Every `ui/shortcuts.js` action resolves to a real i18n key, no key combo is bound twice in one scope, every `data-shortcut` button carries `data-i18n-title` so it actually shows the key, every `withShortcut()` call (static or dynamic) names a real action, and every non-alt action is shown by at least one button (list-only windows and the Ctrl+Tab view switching are exempt). |
| `python tests/tour_check.py` | logic | Every introduction tour step (`ui/tourContent.js`) has its title and text keys in every `ui/i18n/` file, at most three lines, and the step count equals the number of drawing steps. |
| `node tests/camera_css_check.js` | ui | The camera window's copied tokens and control rules match main.css, and every variable it uses is defined. |
| `python tests/contrast_check.py` | none | WCAG text, border and focus-ring contrast across every theme and all eleven windows (camera and manager included), accounting for a dark text-shadow halo where one covers the text. |
| `python tests/expert_menu_check.py` | logic | Every expert tab entry exists once, no `gate:` on an unknown flag, nothing unreachable, every `DEPENDENCIES` pair really carries the parent's gate in the parent's own group; every `EXPERT_NOTICES` entry is declared, shown by exactly one group, has both its strings, and never doubles as a flag key. |
| `python tests/settings_directory_check.py` | logic | Every `SETTINGS_DIRECTORY` entry (the expert search's cross-area hits: normal settings, toolbar, library, backups) points at a real element and a real i18n key; every real setting control in `#settings-main` is either in the directory or explicitly whitelisted as not a setting. |
| `python tests/automation_doc_check.py` | integration | `docs/automation.md`'s generated command table matches `docs/automation-manifest.json` (itself checked against `command_manifest()` in `src-tauri/src/cli.rs` by a `cargo test --lib` case) -- catches a command added to the CLI without the doc being regenerated via `tests/gen_automation_doc.py`. |
| `python tests/layout/modal_scroll_test.py` | ui | Real edit-modal markup plus the shared stylesheet in headless Chromium at five small viewports down to the app minimum: the expanded version history keeps a usable height and Save stays reachable. Also the theme editor (background and accent rows plus the hint: one column at 520 px, two at 900 px, Save reachable in both). |
| `node tests/chainvars_check.js` | logic | `chainVarReport()` (`ui/chainvars.js`): the chain overview's variable check marks each step that asks for a placeholder no earlier step carries, and nothing when every one is fulfilled; reserved self-filling names never count as a gap. |
| `node tests/snap_check.js` | logic | `snapMove()` (`ui/snap.js`), the drag-snap helper the screenshot editor and the video editor share: a dragged shape or overlay snaps onto a canvas line within the tolerance and reports the guide line, and is left untouched beyond the tolerance. |
| `node tests/composer_stack_check.js` | logic | `composerToolCols()` (`ui/composerTools.js`): the composer tool grid gets its column count from the rendered input height (6 buttons: 6, 3, 2, 2 columns at 40, 82, 124, 160 px; 4 buttons at 160 px: 2), never leaves an empty row and survives zero buttons or an unusable height. |
| `python tests/layout/expert_menu_no_field_moved_test.py` | ui | No existing settings row changes its expert-menu group (and so its tab) and the backup window keeps its section order, compared with the checked-in snapshot `tests/layout/expert_menu_groups.json` (refresh with `--update` when a release adds, moves or retires rows). New rows are fine, a moved or removed one fails. |
| `python tests/vm/cdp.py list` | none | Not a gate: the DevTools-protocol driver for VM runs (`list`, `eval`, `errors`, `reload`, `watch`, `act`) against the app's WebView2 windows over an SSH tunnel to the guest's port 9222. |
| `python tests/ui/expert_rows_test.py` | ui | Boots index.html and, for a table of expert rows, reads the tab, the group title and the `--expert-depth` each one renders with (chain block, recording cleanup, video-editor and library actions, views limits, colour rows, the fixed-value list); a second boot with the parent switches off asserts the dependent rows are gone. Also greps the help texts for group names that no longer exist. |
| `python tests/ui/select_picker_test.py` | ui | Boots index, video and camera windows, opens the surfaces that build selects on demand (expert tabs, statistics export, screenshot editor text tool, video overlay editor) and asserts every `<select>` has the themed picker attached (`data-select-picker`) and an 8 px radius; drives the keyboard path and the disabled-select case. |
| `python tests/ui/minor_layout_test.py` | ui | Small guards on `index.html` (and the launcher and tray pages) against `tests/ui/tauri_stub.js`, one probe each: the library tab and header counts leave an archived prompt out while the archive toggle hides it (never "12 of 13" unfiltered); the copy history tag row stays one sideways-scrolling line with no scrollbar at the 680 px minimum width; the expert menu tab strip (German, 680 px) scrolls without a bar, fades the edge that has more tabs and keeps the active tab in view on open and on choosing; the expert search placeholder (German, 680 px) is fully visible; the tag manager (German, 680 px) keeps a cut tag name readable, its three action buttons visible on the name's line and every row one line tall; the two System section in the settings stays one line with every item centred on it; the grid tile names of the demo tiles share one font size and "Prompt 10" sits on one line at 880x600 and 680x460, while a long name keeps the wrapping fallback; with Windows text at 150 % and the 680x460 minimum window the settings dialog stays inside the window and the backup overview cards show their values unclipped; at Windows text 100, 150 and 225 % the main grid keeps its tile titles inside their tiles and the header title uncut, the quick launcher (`launcher.html`, 560x420 grown by the factor) shows its search field, four whole rows and the key hints, and the tray menu (`tray.html`, sized like `tray_window_logical_height`) neither scrolls nor cuts a row. |
| `python tests/ui/smoke_test.py` | ui | Boots the real `index.html` against `tests/ui/tauri_stub.js` and walks every window (see below). |
| `python tests/perf_hot_paths.py` | ui | Times the Rust search at 10000 prompts and the UI hot paths at 1000, 5000 and 10000 prompts, plus the video editor. Use `--rust-only` to run the Rust timing without Chromium, `--n 100000` to run the UI stages at one large library size against the big-library budgets. |
| `node tests/ui/dialog_queue_check.js` | ui | The shared confirm dialog (`ui/dialog.js`, real file in a node vm over a fake DOM): a dialog opened while another is on screen waits and shows after it, each answer reaches its own caller, Escape (`dismissConfirm`) answers only the showing dialog, and an idle queue still opens at once. |
| `node tests/ui/boot_parallel_check.js` | ui | Independent startup and refetch reads run side by side: the real `loadJournal` (`ui/journal.js`) and the `boot()` of `ui/launcher.js` and `ui/tray.js` cut out and run in a node vm with a counting fake invoke (all calls resolve after a delay, the highest number in flight is kept): 2 for the journal, 4 for the launcher, 2 for the tray; a failed journal read still leaves the other's data. |

Visual review (not a gate; each page runs in an iframe of the exact shot size and scrollbars are drawn as in the app): `python tests/ui/shots.py [--size 680x460] [--lang de] [surface ...]` writes full-size screenshots of the real UI against the stub to `.tmp/shots` (`--size`, `--lang`, `--theme`, `--scale` take comma lists, `all` for every language or built-in theme; surfaces or `@settings`, `@library`, `@tiles`, `@snip` groups: main, settings, settings_end, expert, library, history, tilemenu, movefolder, folderpick, editor, folder, folders_mix, folders_mix_small (four folders of 2, 3, 6 and 12 members), help, backup, snipedit, snip_edit_ocr (the text recognition crop view), snipdraw, snipsel, or a page like `video.html`). Side windows (`vars.html`, `tray.html`, pills, recording bar, launcher, camera, video) follow `--lang` and `--theme` like the main window; the pink "Neon" accent appears only when a shot selects that custom theme.

Tests read the dictionaries through `tests/i18n_load.js` / `tests/i18n_files.py`, never by opening a language file directly. The help articles load through `tests/help_load.js`.

### `source_hygiene.py` in detail
Covers line **and** block comments (`/* */`, `<!-- -->`), the spelled-out forms
("point 194", "Item 2", "Runde F", "Phase B"), ranges (`90-94:`), decision dates
(`(21.08.)`) and a comment that is nothing but a number (`// 43`). String literals are
blanked first, so a URL in code is never read as a comment. Known-good exceptions live
in its `EXCEPTIONS` list with a reason each. This is a permanent gate, not a one-time
cleanup.

### `no_emdash.py` in detail
Strips `//` and `/* */` / `<!-- -->` comments before scanning a `.js`/`.html` file (a
comment is out of scope on purpose, cleaned up separately later), then flags any of the
four dash characters left in the visible text: string literals, markup, and every line of
`docs/help.md` and `README.md`. A plain ASCII hyphen (e.g. a `00:12-00:34` time range) is
not one of the four and never trips it.

### `flag_polarity.py` in detail
A default-off feature gated on `noflag-` (or the reverse) parses fine, passes every
other test, and can never fire; only this comparison against `FLAG_LABELS` /
`OPT_FLAG_LABELS` tells the two apart. `--unused` also lists registry keys no stylesheet
mentions - information, not a defect.

### `smoke_test.py` in detail
Walks library, history, tile menu and every expert tab at four viewports plus a 130 %
pass, then `floating.html`, `snip.html`, `folder.html`, `vars.html`, `launcher.html`,
`tray.html`. Fails on any JS error, horizontal overflow, or a string rendered as its raw
i18n key. Layout guards on top: nothing clipped away by a box that cannot scroll to it,
no scroll region under 40 px, every tab and dialog action hit-testable. It also proves
that the Markdown preview renders real nodes and shows injected markup literally, and
that flipping a parent toggle hides its dependent rows without reopening the menu. Two
extra boots of `index.html` (`SEAL_PROBE`, stub flag `window.__STORE_SEALED__`) cover the
store-sealing warning both ways: shown once with its permanent settings row when the
store is unencrypted, and completely absent - with no empty gap left behind - when it is
not. The tight-size pass for overflow, layout and raw keys runs in Italian by default; `SMOKE_LANGS=de,pl` or `SMOKE_LANGS=all` runs it for those languages too (up to 9 minutes per language).

Layout: `tests/ui/smoke_test.py` is the entry (browser lookup, temp dir, suite order, the probe id
check); the suites live in `tests/ui/smoke/`: `harness.py` (paths, window sizes, the one Chrome
call helper `run_chrome`, the manifest recorder), `main_walk.py` (size walk and Italian pass; its
probe is assembled from `walk/w01..w19`, one fragment per surface), `side_windows.py` (the probe scripts live in `side_windows_pill.py`, `side_windows_snip.py`, `side_windows_launcher.py` and `side_windows_camera.py`), `video.py` (the editor probe script is joined from `video_probe_boot.py`, `video_probe_edit.py` and `video_probe_export.py`)
(also the seeded expert boot), `boots.py` (single boots; the probe scripts live in `boots_startup.py`, `boots_vault.py`, `boots_grid.py` and `boots_dialogs.py`), `logic.py` (one main-window boot for
page-logic checks: dialog guards, counters, cooldowns, races, expert-row sync), `logic_focus.py` (one boot per probe: the tag manager handing focus back, the expert menu keeping keyboard focus through a rebuild, a palette-picker drag saving in order with a consistent remap chain) and `findings.py` (the generated findings, spread over `findings_settings.py`, `findings_snip_edit.py`, `findings_snip_close.py` and `findings_snip_tools.py`; the shared screenshot-editor fixtures sit in `findings_snip_common.py`),
`composer.py` (the composer tool buttons and clear X), `whisper.py` (local dictation probes and the Whisper model manager) and `arprobe.py` (the shared one-boot-per-probe runner of `findings` and `composer`). `python tests/ui/smoke_test.py --only <suite>` runs one suite (repeatable; `main_walk`,
`side_windows`, `video`, `boots`, `logic`, `logic_focus`, `video_expert`, `composer`, `findings`, `whisper`, `voice_boot`, `pill_update`, `tile_patch`); without it everything runs.

Suites run up to three at a time, one per four CPU cores, so a four-core CI runner runs them one after the other (`--jobs N`, capped at 3; `--jobs 1` keeps one process and the old order of work). Each suite is its own child process with its own temp tree and browsers, below normal priority and hidden, and the parent prints their output in declared order, so the log reads the same as a serial run. `SMOKE_TIMES=1` prints the seconds each suite took to stderr. A run with `SMOKE_MANIFEST` stays serial.

Probe rule: a probe block starts with `// <id>:` and every failure it pushes starts with `<id>:`;
an id is used by one block only (`<item>` or `<item>-<suffix>`). The entry fails a run that reuses an
id beyond `LEGACY_DUP_IDS`, the frozen list of ids reused before this rule. Cite a probe as
`probe <id> (smoke/<file>)`, never by line.

Refactor proof: `SMOKE_MANIFEST=<file>` writes one line per Chrome call (masked args, timeout,
hash of the staged temp tree); with `SMOKE_MANIFEST_DRY=1` no browser starts and the run
finishes in seconds. Two manifests from the same code are byte-equal.

### `perf_hot_paths.py` in detail
Boots `index.html` against `tauri_stub.js` with the fixture overridden to N synthetic
prompts (10% with an image) across two views, and times four hot paths from the real
DOM's perspective (click to fully rendered): opening the library (all unfiltered rows),
typing a search query, switching views (a full grid re-render), opening the expert menu.
Runs the four paths three times, at N = 1000, 5000 and 10000, each stage against its own
target (1000 keeps the original 400-800 ms, 5000 gets 3x, 10000 gets 6x), and prints one
table covering every stage at the end instead of stopping at the first miss - a real
regression at 10000 must never hide behind 1000 and 5000 passing. All four measured
10-120 ms at 1000 entries on the 30.08. baseline. Set `PERF_QUICK=1` to run only the
1000-entry stage while developing. Separately times the video editor opening a 10-minute
1080p30 recording once (unrelated to prompt count, so not repeated per stage). Needs a
Chromium-family browser (Chrome or Edge); skips cleanly if neither is found. The timings are
wall clock (the page runs in real time, not under a virtual-time budget), so they grow with N
and vary a little from run to run.

`--n <count>` replaces the three stages with one at that size (the 100000 run uses the big-library
budgets: 50 ms per keystroke, 3 s to a usable window, and no single main-thread task over 50 ms,
which the probe reads from the page's long-task entries). The Rust side of the same measurement is
the ignored `perf_store_bench::perf_store_100k` test (and `perf_store_100k_sync`, which also times
the full sync): it seeds 100000 prompts through the production save path and prints one `PERF100K`
line per stage (load, `get_state`, index build, search per query kind, save, export). Run it with
`cargo test --lib --release perf_store_100k -- --ignored --nocapture --test-threads=1`; debug
builds read 5 to 30 times slower and say nothing about the budgets.
The probe also types a one-letter query into the library (`librarySearchLetter`, then scrolls the result
list until further hit pages arrive) and a two-letter query into the global search (`globalSearchLetter`):
its stubbed `search_prompts` pages like the command (`limit`, `offset`, `want`; answer `{ hits, total, wanted }`).

Load on the machine does not read as a regression: each probe times a fixed CPU workload
(`CALIBRATE_JS`, a string build, a sort and a detached DOM) in the same page before, between and
after the timed paths, and every target is multiplied by how much slower the slowest sample ran than
the slowest sample of an idle machine (`CALIB_REF_MS`), never by less than 1. The run prints that
`machine load factor`. A real slowdown of one path leaves the workload alone, so it still fails
its unscaled target; the Rust search target scales the same way. `cargo` runs with half the cores
as `--jobs`.

### Flake rules (found by running the suite under load)
- Never wait on frame production in a virtual-time suite; layout reads are synchronous. A CSS
  animation sits at its start state under virtual time and can still tick between two reads, so a
  probe that compares two rects finishes every animation first, each in its own try (an endless one throws on `finish()` and would stop a shared loop before the dialog animation).
- A probe that switches the UI language at run time lists the target language in `LANG_PRELOADS`
  (`tests/ui/smoke/harness.py`): a dynamic `import()` that is not preloaded can fail to resolve
  under virtual time and the page then never reports ("no probe result"). The probe runner names
  the probe and what the browser said (exit code, dump size, stderr tail) in that failure.
- Timing checks in node use a virtual clock (`tile_image_paint_check.js`), never real timers whose
  spacing a stalled process can stretch; timing checks in a browser scale by the measured load
  (`perf_hot_paths.py`), never by a retry or a looser absolute limit.

## Main-window sources
The main window is several modules under `ui/`. Tests that scan its source text never open
`ui/main.js` directly: they read the list `main_window_modules` in `tests/ui_sources.json`
as one text, the files joined with a newline in list order. Helpers: `tests/ui_sources.py`
(`main_window_files()`, `main_window_source(rev=None)`, a git revision reads the files as
they were there) and `tests/ui_sources.js` (`mainWindowModules`, `mainWindowFiles()`,
`mainWindowSource()`). The Rust tests read the same json at run time. A new module of the
main window is appended to the json in the commit that creates it.

The video editor window works the same way: `video_window_modules` lists `ui/video.js` and the
modules split from it; tests read them through `video_window_source()` (Python) and
`videoWindowSource()` (JS).

The shared stylesheet is split the same way: `main_window_styles` in the json lists the files
under `ui/styles/` in link order; tests that scan it read them as one text through
`mainCss()` (JS) or the `MAIN_STYLES` list (Python), never `main.css` alone.

## Moving code
`python tools/move_check.py [--base REV] [--max N]` proves that a staged change under `ui/`
only moved code: every removed line must reappear as an added line (whitespace, a leading
`export ` and import lines ignored). Stage the change first (`git add`), run it, and pass
`--max` the number of lines the item deliberately rewrites; every unmatched removed line is
printed with its old line number.

## Harness constraints (all three browser suites)
- `smoke_test.py` and `modal_scroll_test.py` load the page in an IFRAME of the exact
  viewport size, because headless Chrome refuses windows narrower than ~500 px.
  `modal_scroll_test.py` needs no frame at all: its page finishes the CSS animations, waits for
  the fonts and reads the layout, which is synchronous. (A `requestAnimationFrame` chain there
  ran out of virtual time under load and the page never reported.)
  `perf_hot_paths.py` loads `index.html` directly in a normal-sized window instead, since
  its own window is never below that floor.
- Timers run on Chrome's virtual clock in `smoke_test.py` and `modal_scroll_test.py`, so a
  probe must never wait on anything needing a real fetch (a dynamic `import()`, for
  example). Under virtual time `performance.now()` stands still during synchronous script,
  so those suites say nothing about speed. `perf_hot_paths.py` therefore runs in real time:
  no virtual-time budget, the probe posts its result to a loopback listener of the runner,
  and the numbers are wall clock.
- The stub recording has no decodable video (its asset URL cannot be loaded), so the video
  editor's zoomed pan check (probe 473, `smoke/video_probe_edit.py`) loads the 514-byte clip
  `tests/fixtures/pan_probe.webm` (VP8, 160x90, 1 s) into the preview for that check only;
  `smoke/video.py` copies it beside the staged page. A clip that does not decode fails the
  check instead of skipping it. Regenerate with ffmpeg:
  `ffmpeg -f lavfi -i testsrc=size=160x90:rate=10 -t 1 -c:v libvpx -b:v 50k -an pan_probe.webm`.
- Native async completions (the canvas PNG encode behind `toBlob`, `FileReader`) do not hold
  the virtual clock either, so `tauri_stub.js` replaces `canvas.toBlob` and
  `FileReader.readAsDataURL` with timer-based versions; a probe sees the same data URL.
- A `</scr` + `ipt>` in a probe string must be split or it ends the probe's own script
  tag.
- Every `PROBE` / `*_PROBE` block is a Python triple-quoted (non-raw) string: a
  JS-intended `\'` is consumed by PYTHON's own escape processing before the browser ever
  sees it, leaving an unescaped quote that breaks the surrounding JS string literal and
  silently kills the WHOLE script tag. It reports as "no probe result" with no JS error,
  because the syntax error prevents the script from ever starting. Write JS string
  literals in these probes without apostrophes or contractions rather than escaping one.

## Environment variables for tests
- `PROMPT_SAVER_ALLOW_MULTI=1` lifts the single-instance rule at launch (no guard plugin, no
  hand-off to a running copy), so a test can start several processes side by side on one data
  folder. The app has no setting for it; unset, empty or any other value keeps one instance.
  Unit test: `several_instances_need_the_environment_variable_set_to_one`.
