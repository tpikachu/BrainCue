# M5 sizes and costs (estimates)

Made-up profile: a 1,700-character résumé, 1,000-character project notes and a 1,000-character job description. Software engineering scenario, default Settings (Short, Bullet points, English, GPT-6 Luna). Tokens are estimated at four characters a token; the provider's usage gives real counts at run time.

## The fixed prefix (system prompt)

- Profile summary 1165 characters, role requirements 550 characters (budgets 1600 and 1600).
- System prompt: 4449 characters, about **1113 tokens** — over OpenAI's 1,024-token cache threshold (GPT-5.6 and later).

## The index

- 6 passages from 2 documents and the JD (requirement lines excluded: they are in the prefix). Build: 0.32 ms (including the store reads). Query: 2.8 µs on average over the 30 fixture questions.
- Per-question user prompt (sources + question): about 74 tokens on average.

## A prepared set (30 questions and answers)

| | Input tokens | Output tokens | Without cache | With cache |
| --- | --- | --- | --- | --- |
| Step 1, the questions | 1115 | ~450 | $0.0003 | $0.0003 |
| 30 answers, typical (~85 out each) | 35612 | 2550 | $0.0048 | $0.0020 |
| **Whole set, typical** | **36727** | **3000** | **$0.0052** | **$0.0023** |
| Whole set, every answer at its output cap | 36727 | 7480 | $0.0074 | $0.0045 |

The token cap per set is **120000** (input + output). A typical set uses about 39727, and a worst case about 44207, so the cap stops only a runaway. At the cap, the most a set can cost is about $0.017.

## One live answer

- About 1187 input and ~85 output tokens: $0.00016 without the cache, $0.00006 with it (prefix cached).
- A cancelled speculative request costs its input (about 1187 tokens) plus whatever had streamed: under $0.0001 each.

Prices: GPT-6 Luna standard tier, per 1M tokens: input $0.10, cached input $0.01, cache write (30 min) $0.125, output $0.50.
