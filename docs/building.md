# Building from source

Requirements: [Node.js](https://nodejs.org), [Rust](https://rustup.rs) (MSVC toolchain).

PDF previews are rendered by PDFium, which is compiled into the exe. Download
`pdfium.dll` (x64) from [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases)
and put it in `src-tauri/` before building, since the build fails without it.

Local speech recognition is whisper.cpp compiled into the exe. Its bindings need libclang: set `LIBCLANG_PATH` to the folder holding `libclang.dll` (an LLVM install's `bin`), or place that folder at `.tools/libclang/bin` in the repo (gitignored, `build.bat` finds it there), and have CMake on the PATH (Visual Studio ships it).

Video export/conversion shells out to ffmpeg, which the installer ships as a
plain file rather than compiling in. Download the gyan.dev "essentials" build
(currently pinned to release
[9.1](https://github.com/GyanD/codexffmpeg/releases/tag/9.1)), extract
`ffmpeg.exe` and `ffprobe.exe` from the zip's `bin/` folder and the zip's root `LICENSE` file (save it as
`ffmpeg-LICENSE`) and put all three in `src-tauri/` before building, since the installer
bundle step fails without them (the portable exe still builds fine; it offers to
download ffmpeg itself on first need instead). The installer carries the license text
beside ffmpeg.exe, and the notices list the source of the pinned build.

```bat
build.bat
```

This is the canonical build path: it regenerates the app icons, builds both the
portable exe and the NSIS installer, writes a `.sha256` sidecar next to the
installer (checked by the in-app updater), and copies everything into `dist/`.

A second run with nothing changed reports "Build is up to date" and exits; `build.bat --force`
(or `FORCE=1`) rebuilds anyway.

or manually:

```sh
npm install
npm run build              # portable exe + NSIS installer
# -> src-tauri/target/release/prompt-saver.exe
# -> src-tauri/target/release/bundle/nsis/Prompt Saver_<version>_x64-setup.exe
```

## Updating the screenshot

`screenshot.png` (shown at the top of this file) and the in-app help's
own picture both come from the bundled sample library, never a real one. To
refresh either: start the app with `--demo`, resize the
window to a fixed size, then take the screenshot the normal way.

## Running the tests

```sh
cargo test --lib                        # in src-tauri/
node --check ui/main.js              # and every other ui/*.js
node tests/i18n_check.js
node tests/terms_check.js
node tests/voice_check.js
python tests/source_hygiene.py          # no process traces in shipped source
python tests/flag_polarity.py           # no feature gate that can never fire
python tests/expert_menu_check.py
python tests/tooltip_check.py
python tests/layout/modal_scroll_test.py
python tests/ui/smoke_test.py
python tests/perf_hot_paths.py          # times four hot paths against 1000 prompts
```

A large library behaves differently from a handful of prompts. `python
tests/gen_perf_corpus.py` writes `test-data/data.db`: 500 prompts, 60 of them
carrying a full-size stored image, so the grid and the library can be measured
against a realistic store instead of a demo one. `test-data/` is ignored by git;
point the app's data folder at it, or copy the file next to the portable exe.

## Tech stack

[Tauri 2](https://tauri.app) (Rust backend, WebView2 frontend) · vanilla HTML/CSS/JS, no bundler, no framework · SQLite store · `arboard` (clipboard), `rfd` (native dialogs), `pdfium-render` (PDF previews), `winreg` (autostart), `windows` (on-device OCR, WASAPI audio), `zip` (ffmpeg/ffprobe download extraction).

Third-party components and their licenses: [THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md)

What the app sends where (only the update check, downloads you approve and voice input): [PRIVACY.md](../PRIVACY.md)
