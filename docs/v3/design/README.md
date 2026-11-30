# BrainCue 3 — design source

These files are the source of the design canvas at https://claude.ai/artifact/71kW7FGaSBZheBujkZ5ZXF. The canvas is private to its owner; ask them to share it. A copy is kept here so the design stays in this repository's history.

- `canvas.json` is the layout: every screen's place on the canvas, plus the notes (today vs new, what's removed, how answers get fast).
- Each `*.dc.html` file is one screen. It is plain HTML plus a small template format, so the markup reads directly even outside the canvas viewer.

| File | Screen |
| --- | --- |
| `Main.dc.html` | 1 · First run, on one screen: name, résumé (optional), key |
| `Home.dc.html` | 2 · Home: profiles, Start with the session-type picker, documents, recent sessions |
| `Setup.dc.html` | 3 · Interview setup: Scenario, company, position, JD, documents, audio, Start |
| `LiveIdle.dc.html` | 4 · In session, before the first question: the slim bar and the one-time shortcut card |
| `LiveAnswer.dc.html` | 5 · In session, answering: a prepared first sentence, then points, sources and actions |
| `LiveCoding.dc.html` | 6 · Live coding: a screenshot area, the approach, the code, the complexity |
| `CueMenu.dc.html` | The live menu (⋯) |
| `Settings.dc.html` | Settings, on one page |

**When the canvas changes,** the PM copies the changed files here and commits them on `v3/main`.
