# BrainCue 3

BrainCue 3 is the Tauri rebuild of BrainCue: Windows first, simpler, and much faster. It is developed on branch `v3/main`. `master` keeps 2.x until 3.0 ships.

| File | What it is | Who keeps it |
| --- | --- | --- |
| [PLAN.md](PLAN.md) | Goals, scope, the speed definition, the architecture outline, milestones and acceptance criteria, working rules | Product manager |
| [DECISIONS.md](DECISIONS.md) | Every product decision, dated, with who made it and why | Product manager |
| [HANDOFF.md](HANDOFF.md) | The engineers' current assignments | Product manager |
| [design/](design/) | Source of the design canvas: every screen | Product manager |
| `results/<milestone>.md` | The engineer's hand-back for each milestone | Engineer |
| `reviews/<milestone>.md` | The PM's review of each hand-back: accepted, or the changes needed | Product manager |

**How work flows:**
1. The PM writes the assignment in `HANDOFF.md`.
2. The engineer works on a milestone branch from `v3/main` (`v3/m0-stealth`, `v3/m1-skeleton`, …) or a spike branch (`v3/s1-speech`) and commits code and `results/<milestone>.md` there.
3. The PM reviews and writes `reviews/<milestone>.md`.
4. Once a milestone is accepted, its branch merges into `v3/main`.
