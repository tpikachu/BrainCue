# Current assignments

Written for: the engineer sessions. From the product manager, 2026-11-30.

Two engineer sessions work in parallel, on separate branches and worktrees. Neither touches the other's branch, `spikes/` folder or worktree. **Read [PLAN.md](PLAN.md) in full first.** The working rules are in §7.

| Session | Assignment | Branch | Worktree | Hand-back |
| --- | --- | --- | --- | --- |
| Braincue - Engineer 2 | M0, the stealth spike | `v3/m0-stealth` | `bc-v3-m0` | `docs/v3/results/M0.md` |
| Braincue - Engineer 1 | S1, the speech-model spike (the measurement half of M3) | `v3/s1-speech` | `bc-v3-s1` | `docs/v3/results/S1.md` |

Both branches start from `v3/main`. Worktrees go next to the main folder (`C:\Users\Dev\Desktop\Braincue\`). Never switch branches in the shared main folder `BrainCue`; other sessions use it.

---

## M0 — the stealth spike

- **Branch:** `v3/m0-stealth`, from `v3/main`. Build only under `spikes/stealth/`, and touch no 2.x app code.
- **Build:** the smallest Tauri 2 app on Windows, with one live-bar window showing static text. It must be:
  - always on top, transparent and frameless;
  - excluded from screen capture, with the flag re-applied quickly if a remote-desktop tool strips it (the 2.x lesson);
  - absent from the taskbar and Alt-Tab;
  - never taking focus.
- **Window variants** (added after the plan was approved): per-pixel transparent, whole-window opacity (the live menu's Transparency slider), and fully opaque. Report which stay hidden on every capture path. If only opaque holds, the design changes to an opaque bar.
- **Lifecycle:** check that hiding survives show and hide, moving, resizing (the answer drop-down grows the window), and display sleep and wake.
- **Interaction and drag** (the user, 2026-11-30): the bar must stay hidden while it is used, not only while it sits still.
  - **Real controls in the bar:** a native `<select>` dropdown, a custom HTML dropdown menu, a tooltip (`title`), a right-click context menu, and a text input with its caret and IME. WebView2 can draw some of these (the native select list, the context menu, tooltips) as **separate pop-up windows** that the capture flag on the bar doesn't cover. Find each one's window, check it in every capture path, and say how it is hidden or replaced (for example, a custom HTML menu instead of a native one, or the default context menu turned off).
  - **Clicks:** clicking a control or opening a dropdown must not take focus from the call window. Record the foreground window before and after.
  - **Drag:** a real mouse drag by the bar's drag area, slow and fast, with a dropdown open during the drag.
  - **Stress:** rapid moves, at least 60 per second for 60 s, mixed with resizes and show/hide, plus a fast drag by real mouse input. Check every frame for a single leaked frame, including during the move itself.
  - Report each case per window variant and capture path. A leak of even one frame is a fail.
- **Test:**
  - Zoom, Google Meet (in Chrome and in Edge) and Teams, each sharing the whole screen and a single window;
  - OBS, display capture and window capture;
  - the Snipping Tool and Print Screen;
  - DeskIn.

  Record at least 2 minutes per tool and check frame by frame, on the second monitor. Also report the process list, memory, installer size and focus behaviour.
- **Steps that need a signed-in app or a second device:** write exact steps and ask the user to run them. Never guess a result.
- **Hand back:** `docs/v3/results/M0.md`, committed on `v3/m0-stealth`, with a clear go or no-go. Recordings stay local, never committed. If stealth fails anywhere Electron 2.x passed, stop and report.
- **Limits:** no paid calls, no real microphone, and no recording of the user's real calls. Don't push.

---

## S1 — the speech-model spike

**Why now:** the speed goal (PLAN §4) depends on how early the interviewer's words reach us. That depends on the Nemotron model and its chunk size, not on the stealth result, so it is measured in parallel with M0. M3 later builds the real audio capture and model download in the app on top of this choice.

- **Branch:** `v3/s1-speech`, from `v3/main`. Build only under `spikes/speech/`, and touch no 2.x app code. Large files (models, audio sets, outputs) stay outside git; commit only code, small fixtures, scripts that fetch or generate the rest, and the result.
- **Runtime:** sherpa-onnx, the runtime v3 will ship. Latency figures must come from it on this machine. Name the front end you used (C API, Rust bindings, Python bindings or the CLI tools) and any reason it would differ in the app.
- **Models (Nemotron only, user decision):**
  - `nemotron-speech-streaming-en-0.6b`;
  - `nemotron-3.5-asr-streaming-0.6b` (multilingual);
  - any larger or newer Nemotron streaming checkpoint that runs on-device. List what you found and why each was or wasn't tested, including license terms for shipping it in an app.
- **Audio set (no real microphone, no paid speech generation):**
  - synthetic interview questions from the free offline Windows voices, with word timings from the voice's word-boundary events;
  - accented and natural speech from freely licensed public sets (record each set's name, license and the exact clips used);
  - technical vocabulary: framework, cloud and algorithm names, in question sentences;
  - call-quality copies of the above: 16 kHz, a low-bitrate Opus round trip and added noise, made with ffmpeg.
- **Measure for each model,** on CPU and on the GPU if one is present (CUDA or DirectML):
  - word error rate overall and on technical terms;
  - speech-to-word latency, p50 and p95: when each word appears in interim text vs when it was spoken, with audio fed at real time;
  - the final's latency after speech ends, using the 2.x endpoint rules (`docs/22-LOCAL-STT.md` in the 2.x tree);
  - CPU, GPU and memory load.
- **Chunk size:** investigate whether a Nemotron streaming configuration with a chunk shorter than 560 ms exists and runs, and measure its word error rate and latency. Don't claim one that isn't measured.
- **Choose:** the most accurate model that stays inside the speed budget. Size and download time don't decide it.
- **Hand back:** `docs/v3/results/S1.md`, committed on `v3/s1-speech`: the comparison table, the chosen model and configuration and why, the machine (CPU, GPU, RAM, driver), what was observed vs inferred, and what wasn't tested. Note which runs overlapped heavy work from the M0 session (screen recording), and re-run the final latency table when the machine is otherwise idle. Then stop for review.
- **Later, not now:** M3 also asks for one real recording from the user, played back with consent. Ask the PM before then; don't request it in S1.
- **Limits:** no paid calls, no real microphone, no capture of the user's calls, no windows on screen 1. Don't push.
