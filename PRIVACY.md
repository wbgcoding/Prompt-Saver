# Privacy

Prompt Saver works on your computer. It has no account, no telemetry, no
analytics and no advertising, and the publisher never receives your prompts,
files, settings or usage data.

## What stays on your computer

Everything you create: prompts, notes, tags, views, images, recordings,
screenshots, backups and settings. The database is sealed with Windows' own
per-account encryption so other standard accounts on the same PC cannot open it in normal use.
Confidential prompts are additionally encrypted with their own vault password.
Installed, the data lives in `%APPDATA%\Prompt-Saver\`; the portable version
keeps it next to its exe. Uninstalling keeps this folder unless you choose to
delete it on the uninstaller's data page. A data folder you moved elsewhere
stays either way; that page names it so you can delete it by hand. Downloaded
ffmpeg and speech models are removed only together with your data.

## When the app connects to the internet

Only in these cases, and never with your prompts or files:

| What | Who receives the request | What is sent | Can you avoid it? |
|---|---|---|---|
| Update check | GitHub (`api.github.com`, `github.com`) | A normal web request for the latest release; GitHub sees your IP address | Yes: switch automatic updates off in the settings |
| Installing an update you accepted | GitHub | The download request | Yes: decline the update |
| WebView2 runtime, only if missing | Microsoft (`go.microsoft.com`) | The download request, after you agree | Install WebView2 yourself |
| ffmpeg for video features, only if missing | GitHub (the pinned ffmpeg build) | The download request, after you agree | Yes: decline the download |
| Voice input | Microsoft's online speech recognition | Your voice audio while you speak, after you agree. Agreeing also turns on Windows' own "Online speech recognition" setting for your account (Settings, Privacy, Speech), which other apps on this PC use too | Yes: voice input is never used without your consent, and you can turn that Windows setting off again there |
| Offline speech model (Whisper) and its voice-activity model, only if you pick offline voice input | Hugging Face (`huggingface.co`) | The download request for the model file you chose, so Hugging Face sees your IP address and which model file you fetch; each file is checked against a pinned SHA-256 hash | Yes: decline the download, or use online voice input |
| Recognition or speech language packs | Windows Update | Windows' own download request, when you install a pack | Yes: install none |
| Looking up the available language packs, once a week in the background and when you open their list | Windows Update, if Windows decides to ask it | Windows' own request for the pack list; Prompt Saver adds nothing to it | No, but it never contains your data |
| Links you click (project page, releases, this page, a speech model's page) | GitHub, or Hugging Face for a speech model's page, through your browser | A normal page visit | Yes |

Text recognition (OCR) runs fully offline through Windows' own recognizer.

## Third parties

GitHub, Microsoft and Hugging Face process the requests above under their own privacy
policies. Prompt Saver passes them nothing beyond what the table lists.

## Contact

Questions or concerns: open an issue at
<https://github.com/wbgcoding/Prompt-Saver/issues>, or report a security
problem privately through the repository's security advisories.

© 2026 BGCoding
