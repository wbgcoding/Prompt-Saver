<div align="center">

# Prompt Saver

**Your prompts, one click away: from a grid, from the search, or from a floating button over any app.**

A local, offline prompt manager for Windows. No account, no cloud, no telemetry.

[![Latest release](https://img.shields.io/github/v/release/wbgcoding/Prompt-Saver?label=download&color=3b82f6)](../../releases/latest)
![Windows](https://img.shields.io/badge/Windows-10%20%2F%2011-0078d4)
![Installer size](https://img.shields.io/badge/installer-~15%20MB-8b5cf6)
![License](https://img.shields.io/badge/license-non--commercial-f59e0b)

![Prompt Saver](docs/screenshot.png)

[Features](#main-features) · [Quick start](#quick-start) · [Download](#download) · [Privacy](#privacy-and-your-data) · [FAQ](#faq)

</div>

---

## Why

- **Faster than a notes file**: click a tile, the text is in your clipboard.
- **Always within reach**: pin prompts as floating buttons that stay on top of every other window.
- **Yours alone**: everything lives in a local file. The app only goes online for things you allow, such as the update check or voice input.

Prompt Saver is made for anyone who reuses the same texts again and again: prompts for AI chats, email replies, code snippets, support answers or checklists.

## Main features

- **Grid and views**: place tiles freely on a grid per view, drag them anywhere, keep several views in tabs.
- **Library and search**: every prompt in one searchable list with tags, favorites, an archive and a trash.
- **One-click copy**: click a tile to copy; a fast second click pastes into the app you were in.
- **Placeholders**: `{?Name}` fields fill in on copy, and date, time and clipboard fill themselves.
- **Floating buttons**: pin any prompt as a small always-on-top button that copies over any other app.
- **Quick launcher and hotkeys**: a global search window, per-prompt hotkeys and a tray menu.
- **Images, files and video**: keep pictures, GIFs, PDFs and videos as tiles, with previews.
- **Screenshots and screen recording**: capture, record and edit, with on-device text recognition and a manager for everything you captured.
- **Voice input**: dictate into the composer and the editor, fully offline through Whisper or online through Windows.
- **Themes and 12 languages**: built-in and custom themes, fonts, scaling, auto-detected language.
- **Backups, versions and import**: encrypted rotating backups, per-prompt versions, a Markdown folder sync.

The full list is in [docs/features.md](docs/features.md); the in-app help explains every setting.

## Quick start

1. Download the installer or the portable exe from the [latest release](../../releases/latest) and start it.
2. Type a prompt into the input line at the bottom and press **Save** (or Ctrl+Enter). It becomes a tile.
3. Click the tile: the text is in your clipboard, ready to paste anywhere.
4. Right-click a tile to edit it, give it a color, a hotkey or tags, or pin it as a floating button.
5. Press **Ctrl+Alt+P** in any app to open the quick launcher, type a few letters and press Enter to copy.

A short guided tour runs on the first start, and the **Help** button in the settings explains every feature.

## Capture tools

The camera and record buttons next to the input line turn the app into a small capture studio:

- **Screenshots** of a region or a window, with an editor for arrows, shapes, text, step numbers, pixelation and cropping.
- **Screen recording** of a window, a region or the whole screen to MP4, with system and microphone audio and a control bar that scales with your screen.
- **Video editor** to cut, trim, crop, speed up, fade and add text, image or key overlays, exported to MP4, WebM, GIF or AVI, with presets for the common cases.
- **Text recognition** that pulls text out of any screenshot, image file or picture on the clipboard, offline with Windows' own recognizer.
- **Recordings and screenshots manager** with previews, sorting, filters, search, a large player view and batch export or delete.

The capture tools can be switched off as a whole if you only want the prompt manager.

## Voice input

The microphone button in the composer and the editor turns speech into text:

- **Offline with Whisper**: the speech model runs on your PC, so no audio leaves it. Pick a model from small and fast to large and accurate; the app recommends one that suits your PC, downloads it after you agree and checks it against a pinned checksum.
- **Graphics card support**: a card with enough video memory does the work much faster; without one, the processor takes over.
- **Spoken commands** such as "comma", "new line" or "delete that" work in the app language.
- **Online through Windows** as an alternative: it sends your voice to Microsoft and only runs after you agree.

## Keyboard shortcuts

| Keys | What it does |
|---|---|
| Ctrl+Alt+P | Open the quick launcher from any app (changeable) |
| Ctrl+K | Search everything inside the app: prompts, history, attachments, settings and help |
| Ctrl+Enter | Save the prompt in the input line |
| Your own combination | Copy (and optionally paste) one prompt from anywhere |

Settings → Hotkeys lists every combination and lets you change each one.

## Privacy and your data

- All prompts live in one local database, sealed with Windows' own per-account encryption.
- Installed, the data sits in `%APPDATA%\Prompt-Saver\`. The portable exe keeps it next to itself, so the whole app fits on a USB stick.
- Backups rotate automatically, are compressed and encrypted, and can carry a password of their own.
- Single prompts can be marked confidential and get their own vault password.
- No account, no telemetry. The app only goes online for the update check (switchable off) and for downloads you approve one by one: WebView2 if it is missing, ffmpeg for video export, a Whisper speech model.

[PRIVACY.md](PRIVACY.md) lists exactly what the app sends where.

## Download

From the [latest release](../../releases/latest):

| File | What it is |
|---|---|
| `Prompt-Saver-Setup-<version>.exe` | **Installer**: all users or current user only, optional shortcuts, upgrades in place |
| `prompt-saver.exe` | **Portable**: one standalone exe, no installation, keeps its data next to itself |

Each release also ships a `.sha256` and a `.sig` file for the installer. The app checks both before an update installs. To check the download yourself, compare this output with the `.sha256` file:

```powershell
Get-FileHash .\Prompt-Saver-Setup-<version>.exe -Algorithm SHA256
```

## System requirements

- Windows 10 (22H2) or Windows 11, 64-bit.
- The Microsoft WebView2 runtime, preinstalled on Windows 11 and current Windows 10. If it is missing, the app offers the official installer on the first start.
- Optional: a Windows language pack for text recognition, ffmpeg for video export and a Whisper speech model for offline voice input. The app offers each when a feature needs it.
- Optional: a graphics card with Vulkan 1.2 and enough video memory speeds up offline voice input; without one, the processor does the work.

## FAQ

**Does it work without internet?**
Yes. Everything except the optional downloads and the Windows online speech recognition works fully offline.

**Can I move my prompts to another PC?**
Yes. Settings → Export writes one backup file with prompts, views, layouts and colors; Import on the other PC reads it back. CSV, TXT and JSON exports are available for the texts alone.

**Can I script it?**
Yes. `prompt-saver.exe --help` lists commands to list, copy, add, edit, search, export and import prompts. See [docs/automation.md](docs/automation.md).

**Does it update itself?**
It can check for new versions, but only after you agree on first start, and you can switch the check off in the settings. A downloaded update runs only if its published checksum matches and its signature is valid; anything missing or wrong blocks the install.

**Do voice input and text recognition stay on my PC?**
Yes, with the offline Whisper models and Windows' own text recognizer. Only the optional online speech recognition of Windows sends your voice to Microsoft, after you agree to it.

**How do I reset or uninstall it cleanly?**
Settings has separate buttons to reset the settings and to delete all data, both with an optional safety backup first. Uninstalling leaves the data folder in place, so delete `%APPDATA%\Prompt-Saver\` yourself if you want everything gone. For the portable version, delete the exe and the data files next to it.

## Build from source

You need Node.js, Rust (MSVC toolchain) and LLVM for the offline speech engine; [docs/building.md](docs/building.md) lists the exact versions.

```powershell
.\build.bat           # portable exe + installer + .sha256, copied to dist\
.\build.bat --force   # rebuild even when nothing changed
npm run dev           # run from source with live reload
```

## More

- [Features and usage](docs/features.md) · [Help](docs/help.md) · [Command line](docs/automation.md)
- [Building from source](docs/building.md) · [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md)
- [Privacy: what the app sends where](PRIVACY.md) · [Security](SECURITY.md) · [Third-party licenses](THIRD-PARTY-NOTICES.md)

## License

Prompt Saver is free for everyone: download it, use it privately or at work, modify it and share it, modified versions included, as long as every copy stays free of charge and keeps the license.
Making money with it is not allowed for anyone: no selling, no paid access, hosting or services built on it, no bundling in paid products, no advertising in it.
This is a source-available, non-commercial license, not OSI open source. See [LICENSE](LICENSE).

<p align="right">© 2026 BGCoding · Made with Claude</p>
