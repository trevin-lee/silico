The STEP worker reads a file: its solids, each once with its places, its product's name, and the number the file gives it, checked, measured, and described; or why the file, or one solid of it, isn't taken. Step I1 of docs/roadmap/import-and-bodies.md, from docs/ports/step-import.md. Nothing in a document uses it yet.

**What it does**

- `Op::ReadStep` in `silico-step-worker`, its bytes sent to it and never a path; `StepWorker::read_step` in the core; the fake's symbolic one.
- OCCT 7.9.3's `STEPControl_Reader` in millimetres, healing on, as FreeCAD's import reads, but for triangles, which it leaves out and counts.
- Each solid is sent as the B-rep the kernel will read, checked and measured as it reads back.
- A solid that isn't sound keeps its number and says why (open, invalid, of no volume to speak of, a tolerance past 1 mm, refused by the kernel), and so do those the file states and an assembly leaves out.

**Hostile files** (the main risk; docs/ports/step-import.md, *The worker*)

- Refused before OCCT goes through them, each naming the entity, wherever a solid rests on it:
  - a file that doesn't hold together: a reference to an entity that isn't in it (OCCT takes the entity at that place instead), a number given twice, a statement it can't parse;
  - one OCCT would read as something else and say nothing of: a number no entity can have, a scope (under which two may have one number), or a text it ends elsewhere than ISO 10303-21 does (it goes on past a comment or a tab after one, through the next statements, and stops short at two apostrophes before a comma);
  - one whose statements, by the standard's grammar, aren't those OCCT read, number for number and in order, as where a second file follows the first;
  - geometry, a placement, or a unit OCCT couldn't read: it goes on with uninitialised memory, crashes, puts the part where it was drawn, or takes a misspelt unit for a metre;
  - a part placed by a shape that's no part's, by a frame that only another shape lists, or by one that doesn't say which way it faces, which OCCT turns by a default of its own;
  - a point past 10⁹, which hangs or crashes it;
  - an assembly or a drawing that holds itself, which takes its stack, or one of more than 100,000 parts, shapes, and solids;
  - a placement that scales, mirrors, or is by neither two frames nor an operator from its shape's own origin;
  - a missing or absurd unit, a context that gives two lengths or two angles (OCCT takes the last), or an inch of radians (it takes metres), and a solid that parts in two units both hold, which it reads in one size;
  - more than 1,000 solids.
- Refused after: more than 1,000 solids by OCCT's count; and any solid that isn't where the file puts it, both places said. Where each stands is worked out in Rust from the file's own frames and held to what OCCT placed, so a part OCCT leaves behind, brings twice, or puts by another's place is loud, by whatever way it came to that.
- **Every use of a shape is accounted for.** Whatever the file says of where a shape goes (a part used in another, a mapped item, a relationship that places one, a transformation) is placed, or shown by a drawing alone, or of nothing solid, or named by its number among what was left out (`StepRead::left_out`); or the file is refused. The uses are found twice, by the walk that places them and by a plain scan of the file's bytes that shares nothing with OCCT or the walk (`step/uses.rs`), and a use only one of them knows refuses the file. And an item of a shape that may be a solid, and that OCCT makes nothing of (a swept disk, a block, a misspelt one, a closed shell by itself), is named by the same scan. The rule is at the top of `uses.rs` and in the port note, *Every use is accounted for*, with what the scan can't tell.
- Contained, in the worker, which is started again: a hang (600 s), a crash (an edge made of itself; 10,000 levels of assembly; numbers of 10³⁰⁰).
- 2,840 files, each a real one with one number changed: every one a read, a refusal, or a contained crash or hang.
- None of the 67 good files at hand (NIST's 33, FreeCAD's 34) is refused by any of these rules.

**A good file it refuses:** a part moved from one frame to another where neither is the world's own and one is turned. OCCT composes the two in the wrong order, so FreeCAD puts the part elsewhere and says nothing; Silico refuses it, saying both places. No STEP file at hand has one. Reading it right is a decision of its own (an OCCT patch, or the place Silico already works out).

**Forms left as they are, and why.** Each is loud, or in no file here, or both (docs/ports/step-import.md, *What the scan can't tell* and *Good files it refuses or names*):

- one use with two faults at once, its kind misspelt and what it refers to misspelt too: the scan has nothing to know it by. It breaks the schema, and OCCT's own note refuses most;
- a length unit of a kind OCCT can't read, beside one in millimetres: read in millimetres. None of 64,610 contexts gives two;
- surfaces a shape lists by themselves (an open shell, a set of faces), which come to nothing and aren't counted: no solid is lost;
- `may_be_in` goes through a shape's ties for each assembly placed in it, so a file made for it can take the 600 s; and a hostile file within the caps can hang or crash the worker, which is started again.
@LEFT@

**Tests, and where their values come from**

- Volumes, areas, centres, and boxes by hand; each damaged file's outcome by the rule it breaks.
- Good assemblies broken one statement at a time, every way a use can be (misspelt, dangling, of another kind, of fewer kinds, given twice, another's): each refused or naming what it lost, and never a solid missing or moved in silence. The same done once by hand to the real files at hand: @BROKEN@
- NIST's 33 files against FreeCAD 1.1.3 (`pixi run corpus`).
- The stress test's 54 STEP files, 14 of them by hand (`check-step-hand.py`), byte for byte the same on Linux x86 and macOS ARM (`determinism on macOS`, ten runs of ten).

**Protected file:** `tests/determinism/stress-reference.json` gains 54 entries and changes none. Approved by a fresh Fable agent (2026-12-24, decisions log) for these exact bytes, SHA-256 `8b0768c263255599c6622b67b4da8b4c07d58c9ea8c63ba0b4ebe9180c911ee8`, on condition that `pixi run stress` passes ten of ten on Linux x86 (the gate) and macOS ARM (`determinism on macOS`) at the commit that merges, that `check-step-hand.py`'s bounds go in with it, and that a difference is a finding, never re-recorded.

**Review:** round 1, five opus reviewers (tests, robustness, quality, architecture, port), 29 findings, all answered. Round 2, the same five on the fixes: 12 findings, all confirmed and fixed. Round 3, the same five: one gap in three forms (three lists of what holds what, which disagreed) and its neighbours, answered by one list and by the check of where each solid stands. Round 4, the same five on those fixes: nine mediums, all confirmed and fixed (a solid in two units, places OCCT never goes by, a quadratic pass over a flat assembly, a placement no solid stands by, and rules no test held). Round 5, the same five on those: three mediums, confirmed and fixed (a copy lost from an assembly by mapped items said nothing, a cone in two units of angle was let by, and a rule no test held). Each C++ rule was then made wrong in turn, and a test fails for each but one that changes no answer. Round 6, the same five: robustness, port, and architecture approved; tests found two mediums, both fixed (a mapped part whose misspelt use OCCT passes by was let stand where it was drawn, and what the count of lost items takes depended on which list held them). Round 7, tests on those fixes: approved, its three lows made into tests and a sentence of the note afterwards. All five approved. Then the accounting of uses, since one fault, a use dropped or guessed at in silence, had come back three times: round 8, robustness, found a fourth form (a place in another assembly's shape) and seven smaller things, and round 9 a fifth (a relationship of a kind OCCT reads and doesn't move by) and eight; round 10, asked for what the scan and the walk both miss or both misread, found a solid of a kind OCCT makes nothing of lost in silence, three more of the class, and six; round 11 a tab that carries a frame to another's point, a closed shell lost, a good form of map refused, and seven lows. All fixed or, where no file has the form and it's loud, said in the note. None of the 8,951 different STEP files at hand has one of the forms, or is refused or named by a rule of these rounds, by their text. @ROUND12@

**Mutants:** run after the review approved; counts to follow here.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
