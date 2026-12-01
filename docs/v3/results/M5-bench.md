# M5 offline benchmark

**PLUMBING CHECK — NOT A SPEED MEASUREMENT.** Simulated providers, scripted speech, paused time. The latencies below are the simulator's settings flowing through the real pipeline. Never quote them as BrainCue's speed.

Script: 3 interviews × 18 utterances (spoken variants of prepared questions, novel questions, one correction and one non-question each). Speech 2.6 words/s, text in 560 ms chunks, detection +60 ms, VAD end +300 ms. Paint reported 16 ms after the first sentence is ready.

Simulated provider A: first token p50 1900 ms (p95 ×1.6), 60 tokens/s, cold connect 180 ms. Provider B: first token p50 450 ms.

### Provider A, with a prepared set

Questions answered: 51 · hit rate (prepared + early match + speculative kept): 29/51 = 57%

| Path | Answers | end → first sentence p50 (sim) | p95 (sim) |
| --- | --- | --- | --- |
| early_match | 10 | 0 ms | 0 ms |
| prepared | 7 | 377 ms | 377 ms |
| speculative | 12 | 1880 ms | 2590 ms |
| fresh | 22 | 2702 ms | 3522 ms |

Requests: 36 (speculative 14, fresh 22) · speculative kept 12 · cancelled 2 (0 mid-stream) · failed 0
Speculative tokens: 9330 in / 512 out · cancelled tokens (estimated): 1331 in / 0 out
Early matches 11 · matched at the end 7 · matches replaced by a different final 1 · withdrawn 0
Stale-answer checks: 0 late updates for a replaced revision · 0 stale deltas dropped by the engine (never shown) · 48 cards for 48 question utterances (corrections share a card) · 34 request-backed answers from 34 distinct requests (34 completed): every answer has its own request

### Provider A, no prepared set (speculative and fresh only)

Questions answered: 51 · hit rate (prepared + early match + speculative kept): 24/51 = 47%

| Path | Answers | end → first sentence p50 (sim) | p95 (sim) |
| --- | --- | --- | --- |
| early_match | 0 | — | — |
| prepared | 0 | — | — |
| speculative | 24 | 1986 ms | 3124 ms |
| fresh | 27 | 2730 ms | 3925 ms |

Requests: 51 (speculative 24, fresh 27) · speculative kept 24 · cancelled 0 (0 mid-stream) · failed 0
Speculative tokens: 16027 in / 1020 out · cancelled tokens (estimated): 0 in / 0 out
Early matches 0 · matched at the end 0 · matches replaced by a different final 0 · withdrawn 0
Stale-answer checks: 0 late updates for a replaced revision · 0 stale deltas dropped by the engine (never shown) · 48 cards for 48 question utterances (corrections share a card) · 51 request-backed answers from 51 distinct requests (51 completed): every answer has its own request

### Provider B, with a prepared set

Questions answered: 51 · hit rate (prepared + early match + speculative kept): 29/51 = 57%

| Path | Answers | end → first sentence p50 (sim) | p95 (sim) |
| --- | --- | --- | --- |
| early_match | 10 | 0 ms | 0 ms |
| prepared | 7 | 377 ms | 377 ms |
| speculative | 12 | 447 ms | 719 ms |
| fresh | 22 | 1107 ms | 1268 ms |

Requests: 36 (speculative 14, fresh 22) · speculative kept 12 · cancelled 2 (2 mid-stream) · failed 0
Speculative tokens: 9330 in / 539 out · cancelled tokens (estimated): 1331 in / 27 out
Early matches 11 · matched at the end 7 · matches replaced by a different final 1 · withdrawn 0
Stale-answer checks: 0 late updates for a replaced revision · 0 stale deltas dropped by the engine (never shown) · 48 cards for 48 question utterances (corrections share a card) · 34 request-backed answers from 34 distinct requests (34 completed): every answer has its own request

**PLUMBING CHECK — NOT A SPEED MEASUREMENT.**
