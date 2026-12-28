<div align="center">

<img src="assets/logo.png" alt="BrainCue logo" width="112" />

# BrainCue

### Your personal AI assistant and companion for live conversations

BrainCue listens to the conversation you're in, a meeting, a client call, an interview or a live coding session,<br />
and shows you what to say the moment a question ends, in a bar that stays hidden from screen share.

<br />

![BrainCue is free](assets/badges/free.svg) <!-- status-badge: written by npm run status:set, never by hand -->
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-5b5bf0?style=for-the-badge&logo=windows11&logoColor=white)](#-install)
[![BrainCue 3](https://img.shields.io/badge/BrainCue%203-out%20now-7c6cf6?style=for-the-badge)](../../releases/latest)
[![Speech](https://img.shields.io/badge/Speech-on%20your%20PC-22c55e?style=for-the-badge)](#-privacy)
[![Your own key](https://img.shields.io/badge/AI-your%20own%20key-f59e0b?style=for-the-badge&logo=openai&logoColor=white)](#-what-it-does)

**[⬇️ Download](../../releases)** &nbsp;·&nbsp; **[🌐 Website](https://tpikachu.github.io/BrainCue/)** &nbsp;·&nbsp; **[📝 Release notes](changelog/)** &nbsp;·&nbsp; **[🐞 Report a problem](../../issues)**

<br />

<img src="assets/home.png" alt="The BrainCue home screen: start a meeting, an interview or a live coding session" width="920" />

<sub>BrainCue 3: pick what you're in, choose your documents, and start.</sub>

</div>

<br />

## ✨ What it does

<table>
<tr>
<td width="50%" valign="top">

### 🎯 Answers when the question ends
BrainCue hears the question and answers it from your own documents: your notes, the brief, the agenda, your résumé.

</td>
<td width="50%" valign="top">

### 🫥 Hidden from screen share
The live bar is excluded from screen capture. If Windows ever lets it into a capture, BrainCue tells you and pauses answers on screen.

</td>
</tr>
<tr>
<td width="50%" valign="top">

### 🎙️ Speech stays on your computer
Transcription runs locally after a one-time download of about 464 MB. The audio never leaves your computer.

</td>
<td width="50%" valign="top">

### 🤝 For every kind of call
Meetings, client calls, interviews and live coding. Screenshot a slide, a chat question or a coding problem and get an answer to say.

</td>
</tr>
<tr>
<td width="50%" valign="top">

### 🧭 Picks up where you left off
Every answer knows what was asked before and what you said. A multi-round interview keeps its rounds together, and each round starts from the last one's summary.

</td>
<td width="50%" valign="top">

### 🔑 Bring your own key
Use OpenAI, Claude, or both, and choose which model does each job. Settings estimates what you have spent this month.

</td>
</tr>
</table>

## 📸 A closer look

<table>
<tr>
<td width="50%" align="center" valign="top">
<img src="assets/interview-answer.png" alt="An interview answer with the live transcript pinned underneath" />
<br />
<sub><b>In an interview.</b> What to say, with the conversation pinned underneath.</sub>
</td>
<td width="50%" align="center" valign="top">
<img src="assets/two-problems.png" alt="Two coding problems in one session" />
<br />
<sub><b>Several problems, one session.</b> Switch between them; each keeps its code.</sub>
</td>
</tr>
<tr>
<td colspan="2" align="center">
<img src="assets/live-coding.png" alt="BrainCue during a live coding session: two problems, what to say now, the code with changed lines, and what to say while typing" width="760" />
<br />
<sub><b>Live coding.</b> The problems, what to say now, the code, and what to say while you type.</sub>
</td>
</tr>
</table>

## 🚀 Install

> **BrainCue 3 is about to launch.** The installer will appear on the [releases page](../../releases) on launch day.

1. Download `BrainCue_<version>_x64-setup.exe` from the [releases page](../../releases).
2. Run it. The installer isn't code-signed, so Windows may show a SmartScreen warning: choose "More info", then "Run anyway". It installs for your Windows account only and asks for no administrator rights.
3. Open BrainCue, add your OpenAI or Claude key in Settings, and start a session.

Runs on 64-bit Windows 11, and on Windows 10 from version 2004. BrainCue updates itself when you restart or quit, never during a session.

## 🔄 Coming from BrainCue 2

BrainCue 3 is a new app, rebuilt from the ground up. It installs beside BrainCue 2 and starts fresh: nothing is carried over, and your BrainCue 2 data stays where it is. BrainCue 2 keeps working but no longer receives updates.

## 🗓️ Release history

One file per version in [`changelog/`](changelog/), from 0.1.0 in June 2026 to today. Every release is one commit in this repository.

| Series | Released | What it was |
| :-- | :-- | :-- |
| **3.x** | December 2026 | The rewrite: a new, simpler app. Local speech recognition, the live bar, live coding. |
| **2.x** | July to November 2026 | Local speech recognition and several AI providers. |
| **1.x** | June to July 2026 | The first stable releases. |
| **0.x** | June 2026 | The first builds: live sessions, the overlay, profiles. |

## 🔒 Privacy

- 🎧 Audio is transcribed on your computer and is never uploaded.
- 📁 Your documents and sessions are stored on your computer.
- ✉️ The AI provider you chose gets the question and the context needed to answer it, and a round's transcript when it ends, to write its summary. All of it with your own key.

## 💬 Feedback

Found a bug or want something added? [Open an issue](../../issues). For a security problem, please use [private vulnerability reporting](../../security/advisories/new) and not a public issue.

<br />

<div align="center">

Designed and built by **[tpikachu](https://github.com/tpikachu)**

<sub>BrainCue is free to download and use. © 2026 tpikachu. All rights reserved. See the <a href="LICENSE.md">licence</a>.</sub>

</div>
