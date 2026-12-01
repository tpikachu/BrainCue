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

14. **The live bar never takes focus by accident; typing takes it on purpose** (PM, 2026-11-30, from Engineer 2's early M0 finding).
    - Finding: WebView2's pop-ups (select list, tooltip, context menu) inherit the bar's capture flag and stay hidden. But every click on a plain WebView2 bar activates it, despite WS_EX_NOACTIVATE, because WebView2's input window lives in another process. Handing focus back still blurs the call window.
    - **The live bar uses only HTML controls:** custom dropdowns and no native `<select>`, and the right-click menu is turned off. The main window (Home, setup, settings) is a normal window and is not affected.
    - **Ask (typing) is an explicit typing mode.** A click on Ask or its shortcut takes focus on purpose, and Enter or Esc gives it back to the window that had it. A global keyboard hook is **rejected**: it reads all typing system-wide and looks like a keylogger.
    - **Clicks without focus:** first, a time-boxed try at hosting WebView2 in composition mode, where the app's own non-activating window receives the input. If that fails, use a low-level mouse hook that is installed only while the pointer is over the bar. The engineer reports the effect on proctoring and anti-cheat software as untested until it is measured.

15. **The live bar is a plain Tauri window: no custom host and no hooks** (PM, 2026-11-30). This supersedes the click part of decision 14.
    - **Correction from Engineer 2:** the finding that "every click activates the bar" was a test artefact. The stand-in for the call shared the bar's WebView2 browser process. With a real Chrome or Edge page as the call, a plain Tauri bar (windowed WebView2, `WS_EX_NOACTIVATE`) never took focus. Dropdowns, the native select, tooltips, right-click, and slow and fast drags all gave 0 blurs.
    - **Composition hosting is rejected:** in that mode, WebView2's pop-ups (the select list, tooltips) are created without the capture flag and showed up in captures.
    - **The mouse hook is dropped:** it isn't needed, and it broke typing mode.
    - **Kept from 14:** the live bar uses HTML controls and turns off the context menu, and typing in Ask takes focus on purpose and gives it back (measured: about 3–11 ms to take focus, about 7–8 ms to give it back).
    - **Open:** a bar click can activate the bar when BrainCue's own main window is in front, because both share one WebView2 process. M0 tests giving the bar its own WebView2 data folder, and reports the memory cost.

16. **M0 is accepted as a conditional GO, and M1 starts** (PM, 2026-11-30). The review is in `reviews/M0.md`.
    - Every automated capture path showed 0 frames of the bar, across all three looks, with churn, stress and real input. The PM checked the raw evidence.
    - The go is withdrawn if a user check shows the bar. DeskIn, Zoom, Meet in Chrome, Snipping Tool and Print Screen, and Alt-Tab and the taskbar must pass before M1 is accepted. Teams, Meet in Edge, display sleep and wake, and IME must pass before M6.
    - M1 goes to Engineer 2; Engineer 1 stays on S1.

17. **M1 is accepted locally; M2 goes to Engineer 2, and M3 to Engineer 1 after S1** (PM, 2026-11-30). The review is in `reviews/M1.md`.
    - M1 merges after one fix: the test-only provider override must also reject loopback-looking userinfo (`http://localhost:80@evil.example`).
    - Its final acceptance waits for the user's real-key check, CI on GitHub (after a push is approved) and the M0 user checks.
    - **The heal loop runs only while the bar is visible:** start it, restore the flag, then show. This saves laptop power between sessions. The default schedule stays `timer-period`.
    - **M2 also builds the setup sheet's form,** which PLAN had left without a milestone. Its audio meters come in M3 and the prepared-answer progress in M5.
    - **Click targets for M2:** a returning user reaches the live bar in 2 clicks; a new user in 4 or fewer, plus typing a name and pasting a key.
    - **Reassignment:** Engineer 1 moves from S1 straight into M3, since it already knows the speech stack. This replaces the earlier plan of S1 → M2.

18. **M2 is accepted and merged; M5 goes to Engineer 2** (PM, 2026-11-30). The review is in `reviews/M2.md`.
    - **The typing hand-back doesn't use `set_focus()`.** It lost the focus within 20 ms, as measured. Instead: same-thread activation, plus a guard that hands back any activation the bar gets outside typing mode. If the bar ever takes the activation from another window, the guard gives it back to that window, a call app included; it touches no other window. (Corrected: the first wording said it acted on the bar's own thread only.)
    - **First run still leads to Home,** as designed (4 clicks for a new user, within the target).
    - **Inter is bundled** (a Latin subset, with its OFL licence), because the design uses it.
    - **Next assignments:** Engineer 2 builds M5, the answer engine, offline on text with simulated providers. Engineer 1 keeps the speech chain: S1 → M3 → M4. M5 defines the question-event type that M4 will produce.
    - **M5 has no paid calls.** A real-provider smoke test is proposed with hard caps and goes to the user.

19. **M5 is accepted offline and merged; M6 goes to Engineer 2** (PM, 2026-11-30). The review is in `reviews/M5.md`.
    - **Prepared answer sets start on the setup sheet,** about half a cent a set, never paid twice and never without a key.
    - **The early-match threshold (0.62) is provisional.** M4's acceptance re-measures it on real detected events.
    - **The smoke test:** the PM recommends that the user approve the capped real-provider run (45 requests, $0.05 hard stop). M6 first builds the development-only request cap that enforces it.
    - **Shared machine rules:** builds on D:, memory in use under about 38 GB (the pagefile is on C:), and quiet windows for Engineer 1's timing runs. C: fell to about 2 GB when three model processes and a stray C: build ran together.

20. **ml-320 is the provisional speech setup; the compute limit stays at 0.5** (PM, 2026-11-30, from S1's clean window).
    - **The result:** on the clean run, ml-320 (multilingual Nemotron, 320 ms chunks) passes word latency (p50 586 ms against 600, and 590 ms at the worst repeat), the final (about 280 ms faster than 2.x) and memory (0.89 GB) on every repeat. It misses compute by 2% (0.511 against 0.5, two streams on 4 threads).
    - **The limit isn't raised to fit a result.** It's headroom for the call app on a laptop. 0.511 on this desktop is a provisional pass. The reference laptop decides, and it will probably be slower.
    - **Latency is re-measured at 4 threads,** so the configuration that ships has both latency and compute measured at the same settings.
    - **M3 plans an automatic choice:** ml-320 by default, falling back to ml-560 when a short compute check on the user's machine exceeds the limit.
    - **No English 320 ms export now.** It's raised only if accuracy shows the English model is meaningfully better.

21. **The reference machine and the minimum machine** (user, 2026-12-01).
    - **Measured on this machine:** a Core i9-10900K desktop (10 cores, 20 threads) with 32 GB of RAM. Every speed and compute number in the plan is measured here.
    - **The minimum machine BrainCue 3 supports:** 16 GB of RAM and a 10th-generation Core i7. A laptop of that kind (for example a 4-core i7-10510U) has far less compute than this desktop, so a provisional pass here doesn't carry over.
    - **What follows (PM):**
      - Decision 20's automatic fallback is **required, not optional.** M3 builds the on-device compute check and the fallback from ml-320 to ml-560. It tests them on this machine against a simulated minimum machine: the speech work pinned by affinity to 2 cores (4 logical processors), with a busy background load. If ml-560 also misses there, M3 says so before going further.
      - **The memory budget follows from 16 GB:** BrainCue's peak, speech model included, stays under 1.5 GB, so it fits beside a call app and a browser. S1's 0.89 GB fits.
      - M8 states the minimum machine in the installer and the README.

22. **The capped smoke test is approved; `v3/main` is on GitHub** (user, 2026-12-01).
    - **The smoke test** runs once the M6 request cap is built and the PM has reviewed it. Its limits are exactly those in [reviews/M5.md](reviews/M5.md) §4: 45 requests, 60,000 tokens, a $0.05 hard stop, GPT-6 Luna on the standard tier, 15 minutes. The user types the key into the installed build, and no engineer sees it. It also counts as M1's real-key check.
    - **`v3/main` was pushed** to `origin` by the PM, 44 commits ahead of `master`. GitHub's v3 CI runs on pushes to `v3/**`. `master`, the website and releases are untouched. Engineers still don't push their branches.

## Design references

- **The user's references** are screenshots of another product (LockedIn AI): its settings panel, session-type menu, live menu, interview setup and live screen.
- **How they're used:** as interaction references only. BrainCue keeps its own look and names.
- **Not committed:** the screenshots aren't in this repository, because they are a third party's product UI.
- **BrainCue's own design:** the canvas source is in `design/` (see `design/README.md`).
