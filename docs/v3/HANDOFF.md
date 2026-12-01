# Current assignments

Written for: the engineer sessions. From the product manager, 2026-11-30.

Two engineer sessions work in parallel, on separate branches and worktrees. Neither touches the other's branch or worktree. **Read [PLAN.md](PLAN.md) in full first.** The working rules are in §7.

| Session | Assignment | Branch | Worktree | Hand-back |
| --- | --- | --- | --- | --- |
| Braincue - Engineer 2 | M6: the live bar | `v3/m6-live-bar` | `bc-v3-m6` | `docs/v3/results/M6.md` |
| Braincue - Engineer 1 | S1, the speech-model spike; then M3 (audio and speech in the app), then M4 (question detection) | `v3/s1-speech` | `bc-v3-s1` | `docs/v3/results/S1.md` |

**Done:**
- M0 was accepted as a conditional go ([reviews/M0.md](reviews/M0.md)).
- M1 was accepted locally and merged (`a3baade`, [reviews/M1.md](reviews/M1.md)).
- M2 was accepted and merged (`f6b3dd1`, [reviews/M2.md](reviews/M2.md)).
- M5 was accepted offline and merged (`2608b72`, [reviews/M5.md](reviews/M5.md)).

Branches start from `v3/main`. Worktrees go next to the main folder (`C:\Users\Dev\Desktop\Braincue\`). Never switch branches in the shared main folder `BrainCue`; other sessions use it. Remove worktrees you no longer need once their branches are merged.

**Shared machine:**
- **Disk:** C: is the only SSD and runs nearly full. Every build goes to D: (a worktree-local `.cargo/config.toml` with `target-dir` is the safe way). Stop if C: drops below 5 GB.
- **Memory:** the machine has 32 GB of RAM, and its pagefile is on C:. Keep memory in use under about 38 GB: one heavy job at a time per session.
- **Quiet windows:** when Engineer 1 runs timing measurements, it messages Engineer 2 directly. During a window, run no builds, tests or GUI runs. Editing and reading are fine.

---

## M6 — the live bar

**Read first:**
- PLAN §3 (product scope) and §6 M6;
- [reviews/M0.md](reviews/M0.md) §3 and §4, and [reviews/M5.md](reviews/M5.md) §3;
- decisions 14, 15 and 18 in [DECISIONS.md](DECISIONS.md);
- the design: [design/](design/) `LiveIdle.dc.html`, `LiveAnswer.dc.html`, `CueMenu.dc.html` and `LiveCoding.dc.html`. The canvas these files come from is at https://claude.ai/artifact/71kW7FGaSBZheBujkZ5ZXF.

  The layout, wording and order follow the design. Where it is silent, choose and say so.

**Branch:** `v3/m6-live-bar`, from `v3/main` at `2608b72` or later.

**If Engineer 1's quiet window is running when you start,** write code without building or testing until it messages you that the window is over.

### First: the development-only request cap (for the smoke test)

Before the rest of M6, build the cap the smoke test needs (results/M5.md §9):
- a counter in the provider client that refuses any request past set limits: requests, input plus output tokens, and dollars at list price;
- the model and tier pinned;
- on only in a development build or with an explicit test switch, never in a normal user build;
- tested offline against the stub.

Commit it on its own, and tell the PM when it's ready. The smoke test itself runs only after the user approves it.

### What to build

1. **The live bar, as designed:**
   - **the drop-down answer card,** replacing M5's minimal display. It has the large first line, the points and the sources, and shows the newest revision only (M5's rule stays);
   - **the ⋯ menu** (`CueMenu`): End session moves there, as in the design;
   - Screenshot and Mute in the bar;
   - the Transparency slider, which M0 showed stays hidden from capture at every level;
   - click-through and keep-on-top.
2. **Global shortcuts:** register the stored Settings shortcuts system-wide with `RegisterHotKey` (no keyboard hook, decision 14). A combination another app already holds gets one plain sentence in Settings and the bar.
3. **Live coding and online assessment:**
   - **Screenshot an area** with the region selector, **re-capture the same area** (F6 in the design) and **capture the full screen**.
   - BrainCue's own windows are excluded from capture, so they never appear in the image. Check this, don't assume it.
   - The deeper model gives the approach, the code, the complexity and a line to say. Use M5's `screenshot_prompt()` seam, and send the prompt copy to the PM as a short checkpoint, as in M5.
   - Settings' "Screenshot and coding replies" (Quality, Faster) chooses the model or effort. Propose both, with their costs.
   - **Nothing leaves the machine except the image the user chose,** and only when they trigger it.
4. **The hard requirement:** the live bar never takes the focus from the call: not on a click, the menu, the slider, a shortcut, a screenshot, a streamed answer or a resize.

### Carried forward

- **The guard** (decision 18): log every hand-back to a window in another process (`cross_process_bounces()`). Re-check the guard with click-through, keep-on-top and the region selector. In normal use the count should be 0, and anything else is a finding.
- **A GUI run of a streamed answer** in the bar on screen 2, using the simulated provider.
- **The parse child's memory cap:** a test with a synthetic file, made in code, that balloons past the cap. The child must be killed, with one plain sentence.
- **The main window:**
  - widths below about 1000 px;
  - the light theme following Windows (`prefers-color-scheme`), checked without changing the user's system setting, for example in an emulated preference in a test;
  - the Settings page's alignment against the design.
- **From M0:**
  - mixed DPI and other monitor setups where this machine allows;
  - note in the matrix that OBS's BitBlt window capture is effectively a one-frame test;
  - the ffmpeg rows stay "not tested" unless the user allows the download in your session.

### Accept when (PLAN §6 M6)

- **A full mock interview runs offline end to end on the second monitor,** with simulated providers. It is driven by scripted question events, with Ask and a screenshot question.
- **The M0 matrix is re-run on the real UI.** Use the M0 tools in `spikes/stealth/`: probe, driver, recorders, OBS runner and analyser. Results are 0 protected frames, the controls visible in every frame, and the focus never taken from the call, now including the answer card, the menu, the slider and the region selector.
- Every new setting is stored, read back and tested; the UI tests stay offline; the local CI is green.

### User steps to list in the hand-back

M6 is where these become due (reviews/M0.md §3):
- Teams;
- Meet in Edge;
- display sleep and wake;
- IME, only if the user types with one;
- the DeskIn, Zoom, Meet in Chrome, Snipping Tool and Alt-Tab checks, if they're still not done.

Write each as exact steps on the M6 build, as in results/M0.md §9.

### Hand-back

Write `docs/v3/results/M6.md`, committed on `v3/m6-live-bar`. Include:
- what was built, against the design, with every deviation named;
- the request cap, and how it's switched on;
- the screenshot path and its prompt copy;
- the M0 matrix re-run, with numbers;
- the focus results;
- the test output;
- what wasn't tested;
- the user steps.

Then stop for review.

**Limits:**
- No paid calls (the smoke test waits for the user).
- No real microphone.
- GUI only on screen 2.
- Don't push.
- Leave `spikes/speech/` and `docs/v3/results/S1.md` alone.
- Commit as `tpikachu <46133358+tpikachu@users.noreply.github.com>` with the `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` footer.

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

### Notes for M3, from the M2 review

- **The audio seam:** `ui/src/main/Audio.tsx`. `AudioCard` draws whatever `AudioState` it's given (a status, and per source the device and a 0–1 level). The sheet passes `placeholderAudio(kind)` today; M3 replaces that one call. `bc-core::audio` keeps its M1 trait.
- **Settings → Speech recognition** offers "On this device" and "Cloud". Say in S1 or M3 whether a cloud path exists in 3.0. If it doesn't, the row goes.
- **M4's question events** are defined by M5 in `bc-core` (see the M5 section). The PM passes the contract on once it's stable.

### The question-event contract for M4 (stable, from Engineer 2)

M4's detection produces `bc_core::detect::QuestionEvent`. It's defined on `v3/m5-answer` at `c5cf3c0`, and its full contract is the module doc of `crates/bc-core/src/detect.rs`. Read it with `git show c5cf3c0:crates/bc-core/src/detect.rs`; it reaches `v3/main` when M5 merges.
- **Fields:** `utterance` id, `source` (`them` or `me`), the whole `text` so far, `is_final`, `is_question`, `complete`, `confidence`, and `spoken_start_ms`, `spoken_end_ms` and `emitted_ms` on the session clock (the same clock as `stt::Transcript`).
- **Rules:** an event every time detection's view of an utterance changes. Exactly one final, which is the last event. Verdicts may flip. `complete` may come before the final, and it triggers the speculative request. Non-questions are still sent. The final's `spoken_end_ms` is the VAD end of speech, where the PLAN §4 metric starts. Only `them` is answered.
- **Being added (PM, 2026-11-30):** an optional `corrects: Option<u64>`. With it, detection can say a new utterance corrects or continues an earlier question ("sorry, I mean…"), so the engine replaces that answer instead of opening a second card (PLAN §6 M4, ordering).
- **Fixtures:** the event serialises to JSON, so M4 can record real event streams as fixtures that M5's benchmark replays.

### Notes for M4, from the M5 review

- **The question-event type is now on `v3/main`** (`bc_core::detect::QuestionEvent`, with `corrects`), since M5 merged at `2608b72`.
- **M4's acceptance re-runs M5's early-match sweep on real detected events** (`cargo test -p bc-core sweep -- --nocapture`, with your recorded event fixtures), and the threshold is set from that. Today's 0.62 is provisional.
- Ask in the bar feeds the engine until M4 exists. M4 replaces it as the main input, and Ask stays as a manual input.
