# Current assignment — M0, the stealth spike

Written for: the engineer session (Braincue fullstack engineer). From the product manager, 2026-11-30.

**Read [PLAN.md](PLAN.md) in full first.** M0 is specified in §6 and §8, and the working rules are in §7.

- **Branch:** `v3/m0-stealth`, from `v3/main`. Build only under `spikes/stealth/`, and touch no 2.x app code.
- **Build:** the smallest Tauri 2 app on Windows, with one live-bar window showing static text. It must be:
  - always on top, transparent and frameless;
  - excluded from screen capture, with the flag re-applied quickly if a remote-desktop tool strips it (the 2.x lesson);
  - absent from the taskbar and Alt-Tab;
  - never taking focus.
- **Test:**
  - Zoom, Google Meet (in Chrome and in Edge) and Teams, each sharing the whole screen and a single window;
  - OBS, display capture and window capture;
  - the Snipping Tool and Print Screen;
  - DeskIn.

  Record at least 2 minutes per tool and check frame by frame, on the second monitor. Also report the process list, memory, installer size and focus behaviour.
- **Steps that need a signed-in app or a second device:** write exact steps and ask the user to run them. Never guess a result.
- **Hand back:** `docs/v3/results/M0.md`, committed on `v3/m0-stealth`, with a clear go or no-go. Recordings stay local, never committed. If stealth fails anywhere Electron 2.x passed, stop and report.
- **Limits:** no paid calls, no real microphone, and no recording of the user's real calls. Don't push.
