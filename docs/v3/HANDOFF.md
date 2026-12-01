# Current assignments

Written for: the engineer sessions. From the product manager, 2026-11-30.

Two engineer sessions work in parallel, on separate branches and worktrees. Neither touches the other's branch or worktree. **Read [PLAN.md](PLAN.md) in full first.** The working rules are in §7.

| Session | Assignment | Branch | Worktree | Hand-back |
| --- | --- | --- | --- | --- |
| Braincue - Engineer 2 | M2: first run, Home, profiles, documents, setup sheet and Settings | `v3/m2-home` | `bc-v3-m2` | `docs/v3/results/M2.md` |
| Braincue - Engineer 1 | S1, the speech-model spike; then M3 (audio and speech in the app) | `v3/s1-speech` | `bc-v3-s1` | `docs/v3/results/S1.md` |

**Done:**
- M0 was accepted as a conditional go ([reviews/M0.md](reviews/M0.md)).
- M1 was accepted locally ([reviews/M1.md](reviews/M1.md)). It merges into `v3/main` once its loopback fix is in.

Branches start from `v3/main`. Worktrees go next to the main folder (`C:\Users\Dev\Desktop\Braincue\`). Never switch branches in the shared main folder `BrainCue`; other sessions use it.

**Disk:**
- C: is the only SSD and nearly full; another project is using the space.
- Put `CARGO_TARGET_DIR` and caches on D:. Stop if C: drops below 5 GB.

---

## M2 — first run, Home, profiles, documents, setup sheet and Settings

**Read first:**
- PLAN §3 (product scope) and §6 M2;
- [reviews/M1.md](reviews/M1.md) §3;
- the design: [design/](design/) `Main.dc.html` (first run), `Home.dc.html`, `Setup.dc.html` and `Settings.dc.html`. The canvas these files come from is at https://claude.ai/artifact/71kW7FGaSBZheBujkZ5ZXF.

  The layout, wording and order of things on screen follow the design. Where it is silent, choose and say so.

**Branch:**
- `v3/m2-home`, from `v3/main` once M1 has merged.
- Until then, start from the M1 fix commit on `v3/m1-skeleton`; the PM merges exactly that commit.

**Added to M2's scope (PM decision 17):**
- **The setup sheet's form.** PLAN gave it no milestone, and Home's Start leads straight into it.
- **Two items carried from M1:** the heal loop runs only while the bar is visible, and typing hands the focus back to our own main window.

### What to build

1. **First run (one screen):**
   - name, résumé (optional, drop or browse) and the OpenAI key;
   - the key is checked when the user continues (the stub in tests);
   - a failed check says why, in plain words, and keeps what was typed.
2. **Home:**
   - **Profiles** list, with New profile, rename and delete (delete asks to confirm).
   - **The Start card** with the session-type picker:
     - Interview: Live, Mock practice, Live coding;
     - Other: Meeting, Online assessment.

     Mock practice is shown but disabled with "coming later" until M7.
   - **The profile's documents:**
     - drag and drop **anywhere on the window**, plus browse;
     - PDF, DOCX and TXT parsed to text;
     - rename and remove.
   - **Recent sessions,** with Resume. The list and an empty state only; Resume works in M7.
3. **Setup sheet, one per type, prefilled from the last session of that type:**
   - **Interview:**
     - Quick setup or Custom prompt;
     - Scenario: General, Software engineering, System design, Product or project manager, Consultant, Cyber security, Data science, Cloud engineering;
     - company and position;
     - job description, pasted or dropped;
     - which of the profile's documents this session uses, or upload another.
   - **Meeting:** title (optional) and documents.
   - **Live coding:** language and documents (optional).
   - **Online assessment:** language.
   - **Placeholders only:**
     - the audio rows with level meters (M3);
     - prepared-answer progress (M5).
   - **Start:**
     - creates the session record with its settings;
     - shows the live bar with its idle state;
     - End session (in the bar, for now) returns to Home.
4. **Settings (one page):**
   - the AI key (replace, check, **Clear key**) and the answer model;
   - response length (Short, Default, Detailed);
   - answer structure (Paragraphs, Bullet points);
   - screenshot and coding replies (Quality, Faster);
   - language;
   - shortcuts: shown and editable, and saved. Registering them globally is M6.

   Every setting is stored, read back on restart, and covered by a test.
5. **Documents' limits:**
   - parsing runs off the UI thread, with size and time limits (propose them, for example 20 MB and 10 s);
   - a file that fails or is too big gets one plain sentence, never a crash or a hang;
   - a scanned PDF with no text says so.

   Name the parsing crates and give a one-line reason for each. Stored text is per profile, and nothing leaves the machine.
6. **Carried from M1:**
   - **Heal loop only while the bar is visible.**
     - Order on show: start the loop, check and restore the flag, then show.
     - Stop the loop only after the bar is hidden.
     - The self-test covers a first show and a show after a period with the loop stopped.
   - **Typing with our own main window in front:** give the focus back through `set_focus()` when the previous window is ours. Add a test.

### Speed and click counts (tested)

Write a UI test that counts clicks and asserts both targets:

| Path | Target |
| --- | --- |
| **Returning user:** Home → live bar, with the setup prefilled | **2 clicks** (Start on Home, then Start on the sheet) |
| **New user:** launch → live bar | **4 clicks or fewer**, plus typing the name and pasting the key. The résumé and company fields are optional. |

Report both counts.

### Evidence

- **Screenshots:** each screen on screen 2, light and dark, saved as small PNGs in `docs/v3/results/M2/`. This is our own UI, so committing them is fine.
- **Tests:**
  - offline UI tests for every screen;
  - Rust tests for profiles, documents, sessions and settings in the store;
  - parsing tests on small fixture files you make yourself (no third-party documents).
- **The installer:** installs, runs first run with the stub key, and uninstalls, on screen 2.

### Hand-back

Write `docs/v3/results/M2.md`, committed on `v3/m2-home`. Include:
- what was built, against the design, with every deviation named;
- the click counts;
- the parsing limits and crates;
- the test output;
- what wasn't tested.

Then stop for review.

**Limits:**
- No paid calls; the real-key check stays a user step.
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
