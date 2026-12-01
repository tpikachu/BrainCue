# Current assignments

Written for: the engineer sessions. From the product manager, 2026-11-30.

Two engineer sessions work in parallel, on separate branches and worktrees. Neither touches the other's branch or worktree. **Read [PLAN.md](PLAN.md) in full first.** The working rules are in §7.

| Session | Assignment | Branch | Worktree | Hand-back |
| --- | --- | --- | --- | --- |
| Braincue - Engineer 2 | M1, the skeleton and foundations | `v3/m1-skeleton` | `bc-v3-m1` | `docs/v3/results/M1.md` |
| Braincue - Engineer 1 | S1, the speech-model spike (the measurement half of M3) | `v3/s1-speech` | `bc-v3-s1` | `docs/v3/results/S1.md` |

**Done:** M0 is accepted as a conditional go and merged (see [reviews/M0.md](reviews/M0.md)).

Branches start from `v3/main`. Worktrees go next to the main folder (`C:\Users\Dev\Desktop\Braincue\`). Never switch branches in the shared main folder `BrainCue`; other sessions use it.

**Disk:** C: is nearly full (about 7 GB free), and the space is being used by another project. Put build output (`CARGO_TARGET_DIR`, caches) and any large files on D: or E:. Check which of them is an SSD first; E: is a hard drive. Stop if C: drops below 5 GB.

---

## M1 — the skeleton and foundations

**Read first:** PLAN §5 (architecture) and §6 M1, [reviews/M0.md](reviews/M0.md), and decisions 14 and 15 in [DECISIONS.md](DECISIONS.md).

**Branch:** `v3/m1-skeleton`, from `v3/main` at the M0 merge (`ac59c48`) or later.

**At risk:** M0's go is conditional on user checks that haven't run yet. If one of them shows the bar, the PM stops M1. Build M1 so the stealth module stays separate from the rest.

### The repository root

The v3 app goes at the root and replaces the 2.x Electron app there. 2.x stays on `master` and in history.

- **Remove:** the 2.x app and its build configuration (`src/`, `e2e/`, `drizzle/`, `resources/`, `scripts/`, `media-src/`, the Electron, Vite, Tailwind, Playwright and Vitest configs, and the 2.x `package.json` and lockfile).
- **Keep:**
  - `docs/`: the 2.x docs are still the reference for ideas, and `docs/v3/` is the PM's record;
  - `spikes/`;
  - `changelog/`, as 2.x history (v3's release notes are decided at M8);
  - `LICENSE` and the community files.
- **Rewrite for v3:** `README.md` and `CLAUDE.md` (with `AGENTS.md`, if you add it), so that a session opened on `v3/main` isn't told the 2.x architecture.
- **Workflows:**
  - replace `ci.yml` with the v3 CI;
  - remove `release.yml` until M8, so that a tag on a v3 commit can't publish anything;
  - check the triggers of `pages.yml` and `auto-merge.yml`, and leave them alone unless they would break on this branch.
- **Propose the folder layout** in `results/M1.md`, and list every top-level path you removed.

### What to build (PLAN §6 M1)

- **The project:**
  - a Tauri 2 project with the Rust core modules from PLAN §5, stubbed: `stealth`, `audio`, `stt`, `detect`, `answer`, `provider`, `docs`, `store`, `secrets`, `metrics`;
  - a React and TypeScript UI with the three windows (main, live bar, region selector);
  - typed commands and events between the UI and the core;
  - the SQLite schema with migrations.
- **The `stealth` module, from M0, without the experiments:**
  - capture exclusion before the first show;
  - the heal loop always on;
  - a tool window with `WS_EX_NOACTIVATE`;
  - show and move with `SWP_NOACTIVATE`;
  - the bar's own WebView2 data folder;
  - typing mode, including its end when the user clicks away;
  - HTML controls only, and the default context menu off in the bar.

  Drop the hooks, the composition host and the focus experiments.
- **The heal loop's cost:** measure idle CPU and timer wake-ups with the bar shown, with and without `timeBeginPeriod(1)`. Propose a cheaper schedule only if heal p95 stays under about 5 ms; otherwise keep it as it is.
- **Secrets:** the API key is stored with DPAPI or Credential Manager and never reaches the UI. Check it with the free OpenAI models call.
  - Tests use a local stub, never the real API.
  - Never read the 2.x app's stored key.
  - The check with the user's real key is a user step at acceptance. Write the steps.
- **Quality gates:**
  - CI on Windows: Rust fmt and clippy, unit tests, UI typecheck and tests, and a production build;
  - an unsigned NSIS installer, built locally.
  - Pushing needs the user's approval, which the PM is asking for. Until then, run the same CI commands locally and report their output; don't push.
- **Offline test harness:** it drives the UI with no provider and no real network (2.x's offline guard). The live bar's M0 behaviour gets at least one automated check: the flag is set before the first show, and showing the bar doesn't change the foreground window.
- **Install, launch, store and check a key, uninstall:** test this on this machine, on screen 2.
  - Report the install location, size and what uninstall leaves behind.
  - Use a fake key against the stub, plus the user step for the real one.
- **Merge note:** S1 (Engineer 1) adds only `spikes/speech/` and `docs/v3/results/S1.md`. Don't touch those paths, so the two branches merge cleanly.

### Hand-back

Write `docs/v3/results/M1.md`, committed on `v3/m1-skeleton`. Include:
- the layout and what was removed;
- the crates and libraries chosen, each with a one-line reason;
- the CI commands and their output;
- the installer size, install and uninstall results;
- the heal-loop cost;
- what's stubbed;
- what wasn't tested.

Then stop for review.

**Limits:**
- No paid calls; the free models call happens only in the user's step.
- No real microphone, and no capture of the user's calls.
- GUI only on screen 2.
- Don't push.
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
