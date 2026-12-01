# BrainCue 3

An interview and meeting copilot for Windows. It listens to the call on your machine, spots the questions, and drops a short answer under a slim live bar that **screen shares and recordings don't show** and that **never takes the focus from your call**.

> **Status: in development, not released.** This branch line (`v3/*`) is a full rebuild in Tauri. The released app is **BrainCue 2.x**, on `master`.
>
> - **Plan, milestones, decisions:** `docs/v3/`.
> - **Current milestone:** M5, the answer engine: prepared answers, early match, speculative requests, grounding and the provider client, tested offline. Audio, speech and question detection (M3/M4) are still stubs; until then, Ask feeds the engine.

## What v3 will be

**Profile → Start → session type → one setup sheet → live.**
- Answers come from your own OpenAI key.
- Transcription and question detection run on your machine (NVIDIA Nemotron).
- The goal is the first sentence of an answer on screen within ~0.1–0.15 s of the question ending: answers are prepared or started before the question finishes. See `docs/v3/PLAN.md` §4.

## Layout

| Path | What it is |
| --- | --- |
| `app/` | The Tauri 2 shell: the three windows (main, live bar, region selector) and the typed command and event surface |
| `crates/bc-core/` | The core, with no Tauri dependency. Built: store (SQLite + migrations), secrets (DPAPI), provider (OpenAI client), metrics, profiles, documents (PDF/DOCX/TXT parsing with limits), sessions, settings, answer (engine, prompts, prepared sets, early match), grounding (BM25). Stubbed: audio, stt, detect. |
| `crates/bc-stealth/` | The live bar's stealth: hidden from capture, kept so, no taskbar or Alt-Tab, never activated by accident, typing mode. Windows only. |
| `ui/` | React and TypeScript (Vite), one page per window. The IPC types are generated from Rust (`ui/src/ipc/generated`). |
| `spikes/` | Throwaway experiments, kept as evidence (M0: `spikes/stealth/`). |
| `docs/` | `docs/v3/` is v3's record. The rest is 2.x reference. |

## Build and test (Windows)

You need Rust (stable, MSVC), Node 24, and the WebView2 runtime (built into Windows 11).

```
npm ci
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace          # unit tests; the live-bar self-test; regenerates the TS IPC types
npm run typecheck
npm run test:ui                 # UI tests on a mocked core: no provider, no network
npm run build                   # production build + unsigned NSIS installer
npm run dev                     # run the app with hot reload
```

**Tests never call the real OpenAI API.** The provider is pointed at a local stub. The override (`BRAINCUE_TEST_PROVIDER_URL`) is honoured only for loopback addresses, so a test can't send your key anywhere else.

## Rules that shape the code

- **Stealth:**
  - the live bar is excluded from capture before it is first shown, and an off-thread loop keeps it that way;
  - it is a tool window that never activates, with its own WebView2 data folder;
  - it uses HTML controls only, and has no context menu.

  Typing in Ask takes the focus on purpose, and gives it back. Decisions 14 and 15 in `docs/v3/DECISIONS.md`.
- **Your key:**
  - encrypted with Windows DPAPI for your user account;
  - never sent to the UI;
  - never logged.
- **No paid calls in tests.**

## License

MIT, see [LICENSE](LICENSE).
