# BrainCue 3 — decision log

Kept by the product manager. Append only: a decision that changes gets a new entry pointing back to the one it replaces. Each entry says who decided and what the decision changes.

## 2026-11-24 — 2.3.0 released as stable

- **Decision (user):** release 2.3.0 as a stable version, not another preview, so installed apps update automatically.
- **Source:** the last Codex-reviewed code, `1c89664`. PR #77 merged as `fe5d3ab` and was tagged `v2.3.0`; all three platform builds passed.
- **Known limitation, stated in the changelog:** answer speed misses its targets, with a synthetic median of about 2.4 s against 1.5 s.
- **Outside the release:** the unreviewed speed commits `8406cde` and `2b5bfbe` stay on `feature/interview-copilot-first`.

## 2026-11-30 — BrainCue 3

1. **Simplify drastically.** The user: "Current app is really hard to use." Creating a profile, going to the Library to upload a document and picking a Space per interview is too many steps, and documents are hard to find. "Within a few clicks user should be able to get started."
   - The story is profile → Start → session type → setup → live.
   - Session types: Interview (Live, Mock, Live coding); Other (Meeting, Online assessment).
2. **Remove** light humor, companion settings, insights and global memory ("Forget about it"), and anything else not needed. Make it as simple as possible.
   - The PM's full removal list: Library, Spaces, Memory and memory review, Insights, Sparring, Tailor, Story bank, Companion and persona settings, tours, per-task model pickers and provider tiles.
3. **Speed.** The user: "Answer should be arrived within 100~150ms (at least the first sentence)… avoid really deep think. For live coding, this can be different."
   - The PM noted that a cloud request starting after the question ends can't meet this (2.3.0 measured ~2.4 s).
   - So the design uses prepared answers, early matching and speculative requests (PLAN §4).
4. **Electron → Tauri, a total refactor.** The user's reason: "perfect stealth mode."
   - The PM noted that capture exclusion is the same Windows switch in both, and that a remote-desktop tool stripped it in 2.x.
   - So M0 is a stealth go/no-go spike before anything else.
5. **Interview Scenario picker,** with a different prompt style per scenario (from the user's reference screenshot):
   - General, Software engineering, System design, Product or project manager, Consultant, Cyber security, Data science, Cloud engineering.
   - Quick setup vs Custom prompt.
6. **Start fresh.** No migration of 2.x data.
7. **Windows first;** other platforms later.
8. **Nemotron for live transcription and question detection;** the user's AI model (OpenAI) for answers.
9. **The best transcription model** "to improve the performance", chosen by measurement. Later the same day, the user narrowed this: **keep using Nemotron** for live transcription, so only Nemotron models are compared.
10. **The live session must be "much better"** than the reference app's live screen.
    - Reference: a toolbar of about a dozen icons, and a 12-step tour shown during the session.
    - The PM's design: one slim bar under the webcam with four controls, an answer that drops down under it, and a single shortcut card instead of a tour.
11. **The milestones** in PLAN §6 are accepted by the user.
12. **No new repository.** v3 is developed on the new branch `v3/main` in this repository, so "we need to show the history". The PM keeps the necessary docs and artifacts in `docs/v3/`.

13. **A second engineer session, so two spikes run in parallel** (PM, 2026-11-30, after the user added a second engineer session and asked the PM to put it to work).
    - M0 (stealth) stays with the first engineer session, now named **Braincue - Engineer 2**.
    - The second, now named **Braincue - Engineer 1** (the user renamed both sessions the same day), runs **S1, the speech-model spike**: the Nemotron comparison from M3, done early. It doesn't depend on the stealth result, and the speed goal depends on how early words arrive.
    - M3 later builds capture and model download in the app on top of S1's choice. Assignments are in `HANDOFF.md`.

## Design references

- **The user's references** are screenshots of another product (LockedIn AI): its settings panel, session-type menu, live menu, interview setup and live screen.
- **How they're used:** as interaction references only. BrainCue keeps its own look and names.
- **Not committed:** the screenshots aren't in this repository, because they are a third party's product UI.
- **BrainCue's own design:** the canvas source is in `design/` (see `design/README.md`).
