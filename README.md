# BrainCue

**The AI that's in the room with you.** BrainCue is a desktop app for Windows that listens to your interview, meeting or live coding session, and shows you an answer the moment a question ends, in a slim bar that stays hidden from screen share.

This repository is the home of BrainCue's releases: the installer, the release notes for every version, and the product website. Installed copies of BrainCue check here for updates.

[**Download the latest release**](../../releases/latest) · [Release notes](changelog/) · [Report a problem](../../issues)

## What it does

- **Answers when the question ends.** BrainCue hears the question and answers it from your own documents: your résumé, the job description, your notes.
- **Stays out of screen share.** The live bar is excluded from screen capture. If Windows ever lets it into a capture, BrainCue tells you and pauses answers on screen.
- **Speech stays on your computer.** Transcription runs locally after a one-time download of about 464 MB. The audio never leaves your computer.
- **Built for live coding.** Take a screenshot of a problem and get the approach, the code and what to say while you type. A session can hold several problems, and follow-up questions change the code only when you ask.
- **Interviews, round by round.** An interview keeps its rounds together. Each round gets a summary when it ends, and the next round starts from it.
- **Bring your own key.** Use OpenAI, Claude, or both, and choose which model does each job. Settings estimates what you have spent this month.
- **Updates itself** when you restart or quit, never during a session.

## Install

1. Download `BrainCue_<version>_x64-setup.exe` from the [latest release](../../releases/latest).
2. Run it. The installer isn't code-signed, so Windows may show a SmartScreen warning: choose "More info", then "Run anyway". It installs for your Windows account only and asks for no administrator rights.
3. Open BrainCue, add your OpenAI or Claude key in Settings, and start a session.

BrainCue 3 runs on 64-bit Windows 11, and on Windows 10 from version 2004.

## Coming from BrainCue 2

BrainCue 3 is a new app, rebuilt from the ground up. It installs beside BrainCue 2 and starts fresh: nothing is carried over, and your BrainCue 2 data stays where it is. BrainCue 2 keeps working but no longer receives updates. The [3.0.0 release notes](changelog/3.0.0.md) list what changed.

## Release history

One file per version in [`changelog/`](changelog/), from 0.1.0 in June 2026 to today. Every commit in this repository is one release.

| Series | Released | What it was |
| --- | --- | --- |
| 3.x | December 2026 | The rewrite: a new, simpler app. Local speech recognition, the live bar, live coding. |
| 2.x | July to November 2026 | Local speech recognition, several AI providers, interviews first. |
| 1.x | June to July 2026 | The first stable releases. |
| 0.x | June 2026 | The first builds: live sessions, the overlay, profiles. |

## Privacy

- Audio is transcribed on your computer and is never uploaded.
- Your documents and sessions are stored on your computer.
- Only the question and the context needed to answer it go to the AI provider you chose, using your own key.

## Feedback

Found a bug or want something added? [Open an issue](../../issues). For a security problem, please use [private vulnerability reporting](../../security/advisories/new) and not a public issue.

---

Designed and built by [tpikachu](https://github.com/tpikachu).

BrainCue is free to download and use. © 2026 tpikachu. All rights reserved.
