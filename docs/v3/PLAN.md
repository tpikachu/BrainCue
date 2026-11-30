# BrainCue 3 — plan and milestones

Written for: the engineer session building BrainCue 3. From the product manager (Claude, 2026-11-30). This file is the source of truth for v3 scope. Each milestone is returned for review before the next one starts.

The design canvas has every screen: https://claude.ai/artifact/71kW7FGaSBZheBujkZ5ZXF (private to the user; ask them for access if you can't open it). Where this plan and the canvas disagree, this plan wins. Ask before guessing.

## 1. What we are building

BrainCue 3 is a rebuild of the interview and meeting copilot. It has to be **much simpler** and **much faster** than 2.x.

**The whole product, in one line:** profile → Start → pick a session type → one setup sheet → live. From launch to a live answer takes a few clicks.

**Three goals, in priority order:**

1. **Stealth.** The live bar is invisible in every screen share and recording. It doesn't appear in the taskbar or Alt-Tab, and it never steals focus from the call.
2. **Speed.** The first sentence of an answer is on screen within **100–150 ms of the question ending** (definition in section 4). Live coding may take longer.
3. **Simplicity.** A first-time user reaches a live answer from one setup screen and one setup sheet. A returning user needs two clicks: Home → Continue → Start.

**Not in v3.0:** Library, Spaces, Memory and memory review, Insights or reports, Sparring, Tailor, Story bank, Companion and persona settings (tone, humor, presence, budget), guided tours, per-task model pickers, multiple AI providers, macOS and Linux.

## 2. Decisions already made

| Decision | Source | Consequence |
| --- | --- | --- |
| Total refactor from Electron to **Tauri** | User, 2026-11-30, for stealth | Rust core plus a web UI. Nothing in the 2.x main process is reused as code. |
| **Windows first** | User | Capture, stealth and screenshots use Windows APIs only. Design module boundaries so macOS can be added later, but don't build it. |
| **Start fresh** | User | No import or migration from 2.x data. 2.x stays installed side by side and keeps its own data folder. |
| **Nemotron on-device** for transcription and question detection | User | Streaming speech-to-text runs locally. Question detection runs locally. No cloud speech-to-text in v3.0. |
| **The best transcription model**, not the smallest | User, 2026-11-30 | M3 picks the model by measured accuracy and streaming latency on interview speech, using the GPU when present. Size and download time don't decide it. |
| **The user's AI model** for answers | User | OpenAI only in v3.0, with a bring-your-own key, as in 2.x. Normal answers use fast models with no reasoning effort ("no deep thinking"). Live coding uses a deeper model. |
| Interview setup has a **Scenario** picker | User | Each scenario has its own prompt style. **Custom prompt** replaces the style with the user's own text. |
| **The same repository, on a new branch** | User, 2026-11-30 | v3 lives on **`v3/main`**, branched from the 2.3.0 release (`fe5d3ab`), so the 2.x history stays visible. Each milestone gets its own branch from `v3/main` (`v3/m0-stealth`, `v3/m1-skeleton`, …) and merges back after the PM accepts it. `master` keeps 2.x until 3.0 ships. |

The PM keeps the plan, the decision log, the design source and the reviews in `docs/v3/` on `v3/main` (see `docs/v3/README.md`).

## 3. Product scope (v3.0)

**Screens**, as on the canvas:

1. **First run:** your name, a résumé (optional) and the OpenAI key. One screen, and the key is checked when you continue.
2. **Home:**
   - **Profiles** list on the left, plus "New profile".
   - **Start** card with a session type picker:
     - Interview: Live, Mock practice, Live coding.
     - Other: Meeting, Online assessment.
   - The profile's **documents**, with drag and drop anywhere on the window.
   - **Recent sessions**, with Resume.
3. **Setup sheet,** one per session type and prefilled from the last session of that type.
   - **Interview:**
     1. Quick setup or Custom prompt; Scenario; company; position; job description (paste or drop).
     2. Which of the profile's documents this session uses, or upload another.
     3. Audio: interviewer (system audio) and you (microphone), each with a live level meter.

     Then **Start**.
   - **Meeting:** title (optional), documents, audio.
   - **Live coding:** language, documents (optional), audio.
   - **Online assessment:** language. No audio.
   - **Mock practice:** scope is decided at M7 (see there).
4. **Live bar:** a slim bar at the top centre of the screen, under the webcam.
   - Status and timer, and a live caption of what the other side is saying.
   - Four controls: Screenshot, Mute mic, **Hidden** (screen-share state), and the ⋯ menu.
   - The answer **drops down under the bar**:
     - a large first sentence to say;
     - short points;
     - where it came from;
     - Shorter, More detail and Ask.
   - Earlier answers are reached with a shortcut.
   - The first session shows one card with three shortcuts. There is no tour.
5. **Live menu (⋯):** transparency, Hide from screen share, Keep on top, Click-through, answer length, All settings, End session.
6. **Settings,** one page:
   - AI key and answer model;
   - response length (Short, Default, Detailed);
   - answer structure (Paragraphs, Bullet points);
   - screenshot and coding replies (Quality, Faster);
   - language;
   - shortcuts.

**Scenarios** and their prompt styles. The text of each style is product copy, drafted in M5 and reviewed by the PM.

General, Software engineering, System design, Product or project manager, Consultant, Cyber security, Data science, Cloud engineering, and Custom prompt.

## 4. Speed: the definition and how it can be met

**The metric:** time from **the end of the question** (the interviewer's speech end, from local voice-activity detection on the audio) to **the first complete sentence of the answer painted** in the live bar.

The first sentence counts as painted once its full stop is on screen, or once the answer's first line is final. An answer painted *before* the question ends counts as 0 ms.

**Targets on the reference laptop** (both proposed by the PM; the user confirms them at M8):
- **Prepared or speculative hit:** p50 ≤ 150 ms, p95 ≤ 300 ms.
- **Miss** (a fresh answer request): report p50 and p95. It must not be slower than 2.3.0's measured median of about 2.4 s.

General and short Technical questions are measured separately, as in 2.x. Coding questions are measured separately and are not held to the targets above.

**Why this needs a different design, not a faster model:**
- In 2.3.0, the time from the end of the question to the first useful words was **~2.4 s** at the median.
- The provider's first token alone took **~1.9 s**.
- A request that starts once the question has ended can't land in 150 ms.
- Nemotron streaming also decodes in **560 ms chunks**, so the last words of a question reach us up to about 0.6 s after they're spoken.

So the answer must be ready, or already streaming, before the question ends. There are three layers, built in this order:

1. **Prepared answers.** When a session starts, BrainCue generates answers for the ~30 likeliest questions from the scenario, the selected résumé and documents, and the job description. Generation runs in the background, and the setup sheet shows progress ("18 of 30 ready"); you can start before it finishes. Prepared answers are stored with the session.
2. **Early match.** The question is matched against prepared questions **locally**, from its opening words, while it is still being asked. A confident match is shown at once, even before the interviewer finishes. A later, clearly different question replaces it.
3. **Speculative request.** If nothing matches, the answer request to the AI model starts as soon as local detection says this is a question and its intent is clear. If the final question differs materially, that request is cancelled and replaced. Every speculative request is counted, because it costs tokens.

**Report every answer with its path** (prepared, speculative or fresh) and the hit rate. A good median that only comes from prepared answers must say so.

## 5. Architecture outline

The engineer chooses crates and libraries, and justifies each choice in its milestone result. Everything named below is a candidate, not a decision.

- **Shell:** Tauri 2 on Windows (WebView2). Windows:
  - **Main:** profiles, setup and settings.
  - **Live bar:** frameless, transparent, always on top, hidden from capture, tool-window style.
  - **Region selector:** for screenshots.
- **UI:** TypeScript and React in the web view. Components are reused across windows. Typed commands and events link the UI and the Rust core. The UI never sees the API key.
- **Rust core** has one module per concern:
  - `stealth`: capture exclusion, kept applied (see section 6, M0); taskbar and Alt-Tab hiding; no focus stealing.
  - `audio`: system loopback and microphone capture (WASAPI), level meters and voice-activity detection.
  - `stt`: Nemotron streaming, one stream per audio source, with interim and final text. sherpa-onnx is the known-good runtime from 2.x (C API or Rust bindings).
  - `detect`: question detection on streaming text, with local Nemotron and rules as a fallback.
  - `answer`: prompt building per scenario, prepared answers, early matching, speculative requests with cancellation, streaming to the UI, and grounding from the selected documents.
  - `provider`: the OpenAI client, with streaming, a persistent connection pool and warm-up. It reports timing for every request, the way 2.3.x does in `providers/transport.ts`.
  - `docs`: PDF, DOCX and TXT to text, plus a local index.
  - `store`: SQLite holding profiles, documents, sessions, turns, answers, prepared answers and settings.
  - `secrets`: the API key, encrypted with Windows DPAPI or Credential Manager.
  - `metrics`: per-question timing records, as in 2.x `metrics/latency.ts`, without text.
- **Installer and updates:** an NSIS or MSI installer, plus Tauri's updater, signed with its own key from the first release.

**From 2.x, reuse ideas, not code:**
- the latency record and its honesty rules (`docs/23-INTERVIEW-COPILOT.md` §8 and §10);
- the WDA healing lesson (section 6, M0);
- the Nemotron endpointing lessons (`docs/22-LOCAL-STT.md`);
- the prompt-grounding checks;
- the PERF-01 budget meter idea for paid runs.

## 6. Milestones

Each milestone ends with a commit (or commits), a result file for review (section 7), and the evidence listed. Don't start the next milestone until the review accepts it.

### M0 — Stealth spike (go/no-go for the whole refactor)

**Build:** the smallest possible Tauri app. One live-bar window with static text: always on top, transparent, frameless, excluded from capture, absent from the taskbar and Alt-Tab, and never taking focus when shown or clicked through.

**Test it against:**
- Zoom, Google Meet in Chrome and in Edge, and Microsoft Teams, each sharing the whole screen and a single window;
- OBS, display capture and window capture;
- the Windows Snipping Tool and Print Screen;
- the remote-desktop tool that broke 2.x privacy mode (DeskIn).

Earlier finding: DeskIn strips the capture-exclusion flag about every 5.4 s, and 2.x fixed that by re-applying it within ~1.4 ms. Reproduce that test and port the fix.

**Also report:** what Task Manager and the process list show (WebView2 child processes); memory and installer size; whether focus ever leaves the call window.

**Accept when:** every capture path above shows no trace of the bar in a recording. This is verified frame by frame on a recording at least 2 minutes long per tool, on the second monitor (screen 1 belongs to the user). Focus never moves.

**Evidence:**
- a table of tool, mode and result;
- the recordings kept locally (not committed);
- what doesn't hold, said plainly.

**If it fails anywhere Electron 2.x passed, stop** and report before any further v3 work.

### M1 — Skeleton and foundations

The app goes at the repository root of `v3/main`, replacing the 2.x Electron app there (2.x remains on `master` and in history). The engineer proposes the folder layout in the M1 result.

- **The project:** a Tauri 2 project with the Rust core modules stubbed. The React UI has the three windows (main, live bar, region selector), typed commands and events, and the SQLite schema with migrations.
- **Secrets:** the API key is stored with DPAPI or Credential Manager and checked against OpenAI with a free models call.
- **Quality gates:**
  - CI on Windows: Rust fmt and clippy, unit tests, UI typecheck and tests, and a production build;
  - an unsigned installer, built locally.
- **Tests:** an offline test harness that drives the UI without any provider, standing in for 2.x's offline guard. No real network in tests.

**Accept when:** the installer installs, launches, stores and checks a key, and uninstalls cleanly. CI is green.

### M2 — First run, Home, profiles and documents

- **First run:** the one-screen setup (name, résumé optional, key).
- **Home:** profiles; the Start card with the session-type picker; documents with drag and drop anywhere and PDF, DOCX and TXT parsing; recent sessions.
- **Settings:** the one page.
- **Speed and limits:** clicks to reach Start are counted in a test. Document parsing is bounded in size and time, and fails with a plain message.

**Accept when:** a fresh install reaches a filled Start card in one screen, and the click counts hold.

### M3 — Audio and on-device speech

- **Capture:** WASAPI loopback (the interviewer) and microphone (you), each with level meters for the setup sheet.
- **Recognition:** Nemotron streaming, run locally, with one stream per source. The model downloads on first use, with progress, a checksum and a resume after interruption. Show plainly what runs on CPU and what on GPU.
- **Choose the best model by measurement** (user decision). Start with the 2.x models:
  - `nemotron-speech-streaming-en-0.6b`;
  - `nemotron-3.5-asr-streaming-0.6b`, the multilingual one;
  - any larger or newer Nemotron streaming checkpoint that can run on-device.

  Compare them on the same audio set: synthetic interviews, accented speech, technical vocabulary (framework, cloud and algorithm names), and call-quality audio. For each, report:
  - word error rate overall, and on technical terms;
  - speech-to-word latency, p50 and p95;
  - CPU and GPU load, and memory, on the reference laptop.

  Use the GPU when present (CUDA or DirectML), with CPU as the fallback. Pick the most accurate model that stays inside the speed budget. Size and download time don't decide it. **Live transcription stays on Nemotron** (user, 2026-11-30): compare Nemotron models only, and don't evaluate other model families.
- **Endpointing and echo:** carry over the 2.x lessons (`docs/22-LOCAL-STT.md`): chunk-aware endpoint rules, and the laptop-speaker echo of the call in the microphone.
- **Investigate and report** whether a lower-latency Nemotron streaming configuration than the 560 ms chunk exists and is usable, with its word error rate and latency on the reference laptop. Don't claim one that isn't measured.

**Accept when:** the model comparison table names the chosen model and why. In addition, these are reported for that model, on fixed synthetic audio and on one real recording from the user (with consent, played back, not live):
- interim-text latency (speech → word on screen, p50 and p95);
- the final's latency;
- word error rate;
- CPU and GPU load.

### M4 — Question detection

- **Detection:** local, on streaming text: is this a question, is it complete, and what is it about. Nemotron runs locally, with the 2.x rules as a fallback. Each check must finish in well under 50 ms on the reference laptop. Measure on CPU and on GPU, and say which is used.
- **Ordering:** questions are answered in the order they were asked. A corrected question replaces its answer; it never opens a second card.
- **Evaluation:** use a held-out set of transcripts (the 2.x detection fixtures can be the start), and report precision and on-time recall.

**Accept when:** precision is ≥ 95% and on-time recall ≥ 90% (the 2.x M7 targets), with the per-check time reported.

### M5 — Answer engine and speed

- **Prompts:** a prompt style per scenario; Custom prompt; response length and structure. A complete prompt-copy draft goes to the PM for review.
- **Prepared answers:** generated at Start, with progress on the setup sheet.
- **Early matching** on partial questions, and **speculative requests** with cancellation (section 4).
- **The provider client:** a pooled, kept-alive connection; warm-up when the other side starts speaking; per-request timing that includes failures. See 2.3.x commits `8406cde` and `2b5bfbe` for what to record.
- **Grounding:** from the selected documents only, with sources shown under each answer.
- **An offline benchmark** that uses simulated providers. It is a check of the plumbing and **never** quoted as speed.

**Accept when:** offline, all three paths (prepared, speculative, fresh) work, cancel correctly and never show a stale answer. The latency record attributes every answer to its path.

### M6 — Live bar

- **The UI:** the bar, the drop-down answer, the menu, shortcuts and the first-session hint card, exactly as on the canvas. It uses the stealth module from M0.
- **Live coding and online assessment:** screenshot an area, re-capture the same area (F6), and capture the full screen. The deeper model gives the approach, the code, the complexity and a line to say. Nothing leaves the machine except the image you chose.
- **Hard requirement:** the live bar never takes focus from the call.

**Accept when:** a full mock interview runs offline end to end on the second monitor with simulated providers. Stealth from M0 still holds with the real UI, so re-run the M0 matrix.

### M7 — Remaining session types and history

- **Meeting:** a summary on demand, and answers to questions addressed to you.
- **Session history and Resume:** a session continues with its context.
- **Mock practice:** the PM decides its scope with the user before M7 starts. The likely shape is an AI interviewer that asks questions aloud while the bar helps, with nothing saved. Don't build it before that decision.

### M8 — Release candidate 3.0.0 (Windows)

- **Live speed run:** a measured run on the reference laptop against section 4. It needs the user's **explicit approval of a paid run** with hard caps. Propose the caps, fixtures and stop conditions first, as the 2.x PERF-01 plans did.
- **Stealth regression:** the full M0 matrix on the release build.
- **Release:** the installer, the Tauri updater (its signing key generated and stored safely; never committed), release notes, and the user's go-ahead to publish.

## 7. Working rules (carried over from 2.x)

- **Commits:** commit as `tpikachu <46133358+tpikachu@users.noreply.github.com>`, with the footer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Work on a branch, never on `master`. Push, publish or tag only when the user asks.
- **No paid calls without approval.** No paid provider calls, real microphone or real capture of the user's calls without explicit approval for that run. Synthetic audio and recordings the user provides are fine.
- **Second monitor.** GUI tests and anything that opens windows run on the second monitor. Screen 1 belongs to the user.
- **Evidence.** Every correction gets a test that fails before it and passes after.
- **Honest reporting:**
  - simulated timing is never presented as measured speed;
  - say what was observed and what was inferred;
  - say what wasn't tested.
- **Hand-back:** at the end of each milestone, write `docs/v3/results/<milestone>.md` (for example `M0.md`) and commit it on the milestone branch. Open it with a "Written for:" line. Include what was built, the evidence, the limits and what's next. Then stop for review. The PM's review goes in `docs/v3/reviews/<milestone>.md`. The current assignment is always `docs/v3/HANDOFF.md`.
- **2.x stays maintainable.** Don't break or delete the 2.x app while v3 is built. 2.3.x fixes (for example, the reviewed parts of `8406cde` and `2b5bfbe`) go through their own PRs.

## 8. First assignment

**Start M0 (the stealth spike) now,** on branch **`v3/m0-stealth`** from `v3/main`, under `spikes/stealth/`.

**Return** `docs/v3/results/M0.md` with:
- the capture matrix (section 6, M0);
- the recordings' location (local only);
- process-list, memory and installer-size observations;
- focus behaviour;
- a clear go or no-go recommendation.

No paid calls are needed or allowed for M0.
