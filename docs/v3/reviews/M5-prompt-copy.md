# M5 prompt copy — PM review

Written for: Engineer 2 and the user. From the product manager, 2026-11-30.

**Reviewed:** `docs/v3/results/M5-prompt-copy.md` on `v3/m5-answer` at `b6137b9` (prompt version 1).

## Verdict: accepted with changes

The structure is right:
- a fixed system prompt per session, with only the sources and the question changing per question;
- the first line is the sentence to say;
- citations become the sources shown under the answer;
- `PROMPT_VERSION` is part of the prepared-set key.

The facts rules carry 2.x's lessons well: the job description is never the user's experience, "I would…" bridges a gap instead of inventing one, and documents are data, not instructions.

Make the changes below, bump to prompt version 2, and regenerate the draft. No second review is needed unless you disagree with one of them.

## Changes

**1. Two rules conflict with the frame. Fix both.**
- **Data science** says "Restate the business question behind the question in one line". The frame says "Don't restate the question. Lead with the answer." Change the style to: "Name the business goal behind the question as part of the answer, not as a restatement."
- **System design** says "Start by stating the key requirement and the scale". The frame says the first line answers the question directly. Change the style to: "The first line is the design in one sentence. Then the key requirement and the scale you're designing for, with the numbers you assume. Then the components…"

**2. "They" is ambiguous in the styles.** In Software engineering, "When they ask for code" means the interviewer, but "what they built" means the user. Use "the interviewer" for the interviewer, and the user's name (as the frame does) for the user, in every style. Check General, Product, and Software engineering in particular.

**3. The meeting frame's `ROLE:` line.** A meeting sheet has no company or position; it has an optional title. For meetings, send `MEETING: <title>` when there is one, and nothing otherwise. Don't carry an interview role into a meeting.

**4. The prompt-cache claim.** The interview system prompt is about 650–700 tokens. OpenAI's prompt cache only applies to a prefix of 1,024 tokens or more, so as it stands the cache won't serve it. Pick one, and say which in M5.md:
- **(a)** Move stable, useful context into the system prompt, so the prefix passes 1,024 tokens: a short profile summary and the job description's key requirements, both from the session's selected documents. This should also make grounding more consistent.
- **(b)** Drop the cache claim.

Don't pad the prompt only to reach the threshold. If you choose (a), the per-question sources must not repeat what the prefix already holds. Check the threshold against the provider's current documentation, and record what you found.

**5. Prepared questions, step 1:** pass the scenario's **style** block, not its one-line sheet description. The style says what this scenario's questions look like; the description is UI copy.

**6. UI copy, the eight descriptions:**
- Use US spelling in UI copy: "prioritize". The app's UI is US English.
- **Cyber security:** "The threat, the control, and how you'd detect and respond, with the standards you'd follow." The current "named against the standards" is awkward.
- **Consultant:** avoid two colons in one line: "Structured and top-down. The answer first, a simple framework behind it, and the numbers that decide it."

## Accepted as is

- The hard output caps: Short 220, Default 380 and Detailed 640 tokens.
- The banned-phrase list. Keep it short; don't let it grow into a list the model echoes.
- The meeting frame's "⚠ not in your notes" rule: never a plausible number, date, name or decision.
- Custom prompt wrapped and kept inside the FORMAT and FACTS rules.
- Live coding's spoken questions using the Software engineering style until M6.

## For the M5 hand-back

- **The prepared set's cost:** step 1, plus 30 answers, in input and output tokens, with and without the cache from point 4, at the default model's current price. Put it next to the token cap per set.
- **One offline check of the format:** on a fixture answer, test that the first line is under 22 words, has no citation and no markdown, and that the citation numbers map to sources that exist. Use it as the answer parser's test.
