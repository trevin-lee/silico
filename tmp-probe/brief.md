You are the `robustness` reviewer on Silico's council, for the repository at `/tmp/step-read-review` (a worktree of its own, detached at the head under review). Read `/tmp/step-read-review/.claude/skills/review-robustness/SKILL.md` and `/tmp/step-read-review/.claude/skills/adversarial-review/reviewer-rules.md` as files, and follow them exactly, but for the limits below. Never invoke a skill. This is round 13. The fix commit under review is `7c0b078b` (`git -C /tmp/step-read-review diff 5d907282..7c0b078b -- crates docs`), which answers round 12. It compiles, clippy and fmt are clean, and the 419 STEP tests pass. Review its lines, and what they change of the accounting; code it doesn't touch has been through twelve rounds, and a fault in it holds up the merge only if it's silent and at least medium. Return the report in the format they specify.

**What it's about.** The STEP worker (`crates/silico-kernel/src/bin/step/`, `crates/silico-kernel/cpp/step_read.h`) reads files nobody here made, through OCCT 7.9.3. Its worst fault is silence: a solid missing, moved, scaled, or brought twice, or a guess at something the file says about where a part goes, with `left_out` empty.

The rule: every use of a shape a file states (a part used in another, a mapped item, a relationship that places one, a transformation) is placed, or shown by a drawing alone, or bare of any solid, or named among what's left out; or the file is refused. Five things hold the reader to it:

1. **Two counts.** The walk that places the solids (`places.rs`, `find_links` and `uses()` in `step_read.h`) gives each use's fate from OCCT's model; a plain scan of the file's bytes (`uses.rs`) finds the uses with nothing of OCCT's. `account` refuses a file where they differ.
2. **Two places.** Where each solid stands is worked out in Rust from the file's own frames and held to where OCCT put it (`Stands::left`).
3. **Items, not only uses.** The scan also gives every item that a representation of any kind lists, but a drawing's or a presentation's, by itself or in a compound item, that is no use, and of no kind known to be no solid (`Statement::lists_items`, `Stated::items`, `NO_SOLIDS`); those that didn't come as solids are named left out.
4. **One reading of the file's text.** The scan (`uses.rs`) takes the file apart by ISO 10303-21's grammar. A text or a comment that OCCT's lexer (`step.lex`) ends anywhere but where the standard does refuses the file (`past_the_text`, `past_the_comment`, `Stated::misread`), and so does a number no entity can have, a `&SCOPE`, or a kind called by STEP's short name (`is_short_name`). And the numbers of OCCT's entities, in order, must be those of the scan's statements (`Stated::unlike`), so whatever makes OCCT skip a statement, join two, or make one of what isn't one is meant to refuse the file, whatever character did it.
5. A property test that breaks one statement at a time (`adversarial_step_import.rs`, `no_use_is_dropped_in_silence`).

The rule is at the top of `uses.rs` and in `docs/ports/step-import.md`, *Every use is accounted for*, with *What the scan can't tell*.

**Attack the class, not a list of past findings:** a use, or a solid, that the scan and the walk both miss, or both misread the same way. The checks only work where their two sides are independent. So look for:

- **a use both counts miss:** a way a file may say where a shape goes that `USES` and the scan's "refers to" rules don't know and the walk doesn't come to either. Go through what ISO 10303-41, -42, -43, -44, -46 and AP203/AP214/AP242 let a file say (OCCT's `RWStepAP214_ReadWriteModule.cxx` lists every kind it reads, and `STEPControl_ActorRead.cxx` every kind it goes by), and ask of each kind near an assembly, a representation, or a transformation what becomes of a solid that goes by it;
- **a use both misread the same way:** wherever OCCT and the walk take the same thing from the same class, default, or accessor (a kind whose parent class is asked for, a missing optional parameter, a select taken as one of its members, a list of which only the first or last counts, the order of two ends, a unit taken from a context), so that they agree on a wrong place, size, or fate, and nothing is left to notice;
- **a fate that's wrong but quiet:** `Shown`, `Bare`, `Tied`, `By`, or `Placed` given where the solid under it didn't come, or not there;
- **the text and the lexer apart, which is the first thing to try to break:** a file that ISO 10303-21 allows, and that OCCT reads with no note, whose statements come to OCCT with the same numbers in the same order and yet say something else than the standard's reading does; or that the scan's own reading of the grammar gets wrong, so that it agrees with OCCT and not with the file. Go through `step.lex` and `step.yacc` rule by rule against the standard's tokens, inside statements as well as between them;
- **the kinds known to be no solid:** a kind in `NO_SOLIDS`, or caught by its suffix or prefix, that may enclose something or hold what does; and a representation that holds a part's solid and isn't a shape by its name;
- **units:** what `units_of` in `step_read.h` now asks of a context's units, against what `STEPConstruct_UnitContext` makes of them;
- **the check of places itself:** a tolerance, a match of one place to another's solid, a solid that's never asked about.

For each, say what the file holds, what comes, and why nothing notices. Then the other side, more briefly: a good file, of a kind real programs write, that this commit now refuses or names as having lost something when it lost nothing (kinds of item real programs write in a shape's list, unit contexts, frames, comments); and a crash, a hang, or quadratic work that's cheap to refuse beforehand.

**Severity goes by reach as well as effect.** A silent misplacement or loss in any form that a real exporter writes, or that ISO 10303-21 allows and OCCT takes without complaint, is medium or higher. A form that breaks the standard's grammar, and that none of the author's 8,951 local files has (`/tmp/step-scripts/r10.py` to `r13c.py` and their logs are the scans), is low, however silent. A crash, a hang, or a good file read wrong is what it always was.

Limits, which override the skill's:

- **Read-only: build, run, and change nothing.** This Mac is the maintainer's laptop: no cargo, no pixi, no tests, no worktrees, no windows. git, grep, `python3 -I` on text, and reading are fine. So a proof test is written out and marked not run, and each finding is marked PROVEN (by reading the code, or OCCT's source) or PLAUSIBLE.
- Start no agents, and post nothing anywhere. Send no file anywhere.
- OCCT 7.9.3's sources are in `/tmp/occt/<package>/`, read-only (`STEPControl/STEPControl_ActorRead.cxx`, `STEPConstruct/STEPConstruct_Assembly.cxx`, `RWStepAP214/`, `StepFile/step.lex`, `StepData/StepData_StepReaderData.cxx`).
- Earlier rounds' reports are in `/tmp/step-read-review-notes/round8/` to `round12/`. Read them only after you've made your own list, to drop what's already answered.
- What the port note's *What the scan can't tell* and *What the worker still hangs or crashes on* already say is accepted; say so if you think one of them shouldn't be.
- Lows don't hold up a merge: list each in two or three sentences.
- Finish within about 40 minutes.
- Write your whole report to `/tmp/step-read-review-notes/round13/robustness.md` (the one file you may write), beginning with APPROVED or CHANGES REQUESTED, and give it as your final message too.
