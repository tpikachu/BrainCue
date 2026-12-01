# Current assignments

Written for: the engineer sessions. From the product manager, 2026-11-30.

Two engineer sessions work in parallel, on separate branches and worktrees. Neither touches the other's branch or worktree. **Read [PLAN.md](PLAN.md) in full first.** The working rules are in §7.

| Session | Assignment | Branch | Worktree | Hand-back |
| --- | --- | --- | --- | --- |
| Braincue - Engineer 2 | M5: the answer engine and speed | `v3/m5-answer` | `bc-v3-m5` | `docs/v3/results/M5.md` |
| Braincue - Engineer 1 | S1, the speech-model spike; then M3 (audio and speech in the app), then M4 (question detection) | `v3/s1-speech` | `bc-v3-s1` | `docs/v3/results/S1.md` |

**Why this order:** the answer engine doesn't need audio. It can be built and tested offline on text, with simulated providers. The speech chain (S1 → M3 → M4) stays with the session that already knows it. The two meet at one seam, the question events (see "The seam with M4" below).

**Done:**
- M0 was accepted as a conditional go ([reviews/M0.md](reviews/M0.md)).
- M1 was accepted locally and merged (`a3baade`, [reviews/M1.md](reviews/M1.md)).
- M2 was accepted and merged (`f6b3dd1`, [reviews/M2.md](reviews/M2.md)).

Branches start from `v3/main`. Worktrees go next to the main folder (`C:\Users\Dev\Desktop\Braincue\`). Never switch branches in the shared main folder `BrainCue`; other sessions use it. Remove worktrees you no longer need (`bc-v3-m1`, `bc-v3-m2`) once their branches are merged.

**Disk:**
- C: is the only SSD and nearly full (about 9 GB free); another project is using the space.
- Put `CARGO_TARGET_DIR` and caches on D:. Stop if C: drops below 5 GB.

---

## M5 — the answer engine and speed

**Read first:**
- PLAN §4 (speed: the metric, the targets, the three layers) and §6 M5;
- [reviews/M2.md](reviews/M2.md) §2 and §3;
- from 2.x, for ideas, not code:
  - `docs/23-INTERVIEW-COPILOT.md` §2 (scheduling), §3 (continuity), §4 (grounding), §5 (model selection), §8 and §10 (evidence and its honesty rules);
  - the 2.x code at `fe5d3ab`, read with `git show fe5d3ab:<path>`: `src/main/services/openai/answer.ts`, `questions.ts`, `src/main/services/rag/`, and the provider transport;
  - commits `8406cde` and `2b5bfbe` (on `master`'s history), for what a request's timing record must hold, failures included.

**Branch:** `v3/m5-answer`, from `v3/main` at `f6b3dd1` or later.

**No paid calls in M5.** Everything runs against simulated providers and the loopback stub. If you want a small real-provider smoke test, propose it with hard caps (requests, tokens, dollars) in your hand-back. The PM takes it to the user.

### What to build

1. **The provider client** (`provider`):
   - streaming answers from OpenAI;
   - a pooled, kept-alive HTTP/2 connection, and a warm-up when the other side starts speaking;
   - a timing record for every request, failures included: connect, first byte, first token, first sentence, end, and how it ended (done, cancelled, failed and why). No text in the record.
   - Choose the endpoint (Responses or Chat Completions) and justify it in one line.
2. **Prompts** (`answer`):
   - a prompt style per scenario (the eight on the sheet), plus Custom prompt;
   - response length, answer structure and language from Settings;
   - grounding from the session's selected documents and its job description only;
   - the live-coding and screenshot prompts are M6. Leave a clear seam for them.
3. **Grounding** (`docs`):
   - a local index of each profile's documents, built when a document is added. Nothing about the documents leaves the machine until a chunk is used in an answer.
   - Choose the method (for example BM25, or a small local embedding model) and justify it, with its build and query time.
   - **Sources are shown under each answer:** the document name, and the passage it used.
4. **The three layers** from PLAN §4, in this order:
   1. **Prepared answers.**
      - About 30 likeliest questions and their answers, from the scenario, the selected documents and the job description.
      - The setup sheet shows progress ("18 of 30 ready"). The user can start before it finishes, and generation carries on during the session.
      - **Never pay twice for the same inputs:** key a prepared set by its inputs (profile, scenario, job description, documents, settings that change answers). An unchanged sheet reuses its set.
      - **Propose when generation starts** (sheet opened, or Start pressed) and the token cap per set, and say what each costs. Generation never starts without a key, and stops when the sheet is left without starting.
      - Prepared answers are stored with the session.
   2. **Early match.**
      - Match the question **locally** against the prepared questions, from its opening words, while it is still being asked.
      - Show a confident match at once. A later, clearly different question replaces it; it never opens a second card.
      - **A wrong match shown is worse than a slow answer.** Measure on a fixture set: the match rate, the wrong-match rate, and how many words it takes. Propose the confidence threshold from that.
      - Each match check must take under 10 ms on CPU.
   3. **Speculative request.**
      - When nothing matches, the request starts as soon as detection says it's a question and its intent is clear.
      - If the final question differs materially, cancel and replace it.
      - Count every speculative and every cancelled request, with its tokens.
5. **The latency record** (`metrics`): per question, the PLAN §4 metric (end of question → first sentence painted), the path (prepared, early match, speculative or fresh), and the provider timing. No text. Report the hit rate next to every median.
6. **A minimal answer display in the bar,** enough to paint the first sentence and time it. The real answer card is M6; keep this one small and replaceable.
7. **The offline benchmark:**
   - scripted interviews as timed text (question events), simulated providers with set latency distributions, and the real pipeline in between;
   - it reports all three paths, cancellations and stale-answer checks.
   - **It is a check of the plumbing and is never quoted as speed.** Say so at the top of its output.

### The seam with M4 (Engineer 1)

M4's detection produces question events; M5 consumes them. **Define the event type in `bc-core`** and feed M5 from scripted text until M4 exists. At minimum, an event carries:
- the source (interviewer or you);
- the text so far, and whether it's interim or final;
- whether it's a question, whether it's complete, and the detector's confidence;
- the time the words were spoken (from the audio clock) and the time the event was emitted.

Write the type and a one-paragraph contract in `docs/v3/results/M5.md`, and tell the PM as soon as it's stable. The PM passes it to Engineer 1.

### Carried over from M2 ([reviews/M2.md](reviews/M2.md) §3)

- **The parse child:** cap its memory with a Windows job object, and return the result over a pipe instead of a temporary file.
- **Inter:** bundle a Latin-subset `woff2` with its OFL licence file, served from the app. The CSP stays as it is.
- **The scenario descriptions:** write all eight with the prompt copy.

### Checkpoint before the end

**Send the PM the prompt-copy draft as soon as it exists:** every scenario's prompt, Custom prompt's frame, the eight one-line descriptions on the sheet, and the length and structure variants. Carry on building while it's reviewed; the copy can change without changing the engine.

### Accept when (PLAN §6 M5)

- Offline, all three paths work and cancel correctly, and **a stale answer is never shown**: tested, including a matched answer replaced by a different final question, and a speculative request cancelled mid-stream.
- The latency record attributes every answer to its path.
- Every new setting and stored record is covered by a test, and the UI tests stay offline.
- The local CI is green.

### Hand-back

Write `docs/v3/results/M5.md`, committed on `v3/m5-answer`. Include:
- what was built, with every choice of crate, method and endpoint and its one-line reason;
- the question-event contract;
- the early-match measurements and the proposed threshold;
- the prepared-answer trigger and token cap, with what each costs;
- the offline benchmark's output, labelled as plumbing;
- the test output;
- what wasn't tested;
- an optional real-provider smoke test proposal, with hard caps.

Then stop for review.

**Limits:**
- No paid calls.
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
