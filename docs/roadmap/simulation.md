# Simulation

**Status: proposed (2026-12-24). Nothing here is built, and it has no milestone number.** The maintainer pulled it forward from ROADMAP.md's stage 3 on 2026-12-24, to run beside the milestones under way: studies, then a design, then his approval of the prototype, then the app, with static stress first. Its design is docs/design/simulation.md (*the design*), decided by Fable on 2026-12-24 with the maintainer's veto open. Its sources:

- **docs/ports/fem.md** (#777): what FreeCAD 1.1.3's FEM module does with CalculiX, its fixes by hash, the tests to port, and 22 questions, which the design's section 20 answers.
- **docs/study/simulation-ux.md** (#772): what SolidWorks Simulation and Fusion do.
- **docs/study/simulation-solver.md** (branch docs/simulation-solver) and the **mesher study** (branch docs/simulation-mesher), both still measuring. The design marks each number that waits on them, **W1** to **W15**, in its section 18.
- **The prototype** (#782), under the maintainer's review.
- **docs/design/quantities-and-materials.md** (#794) for forces, stresses, and a body's material, steps QM.1 to QM.5; **docs/design/bolted-joints.md** (#799), whose simulation levels come after this plan.

**Goal:** a person in the app and an agent over MCP find out whether a part holds:

- how one body is held and loaded, written in the document as text, by its faces' stable names;
- a study that can't run says why before it runs, and which way the part could still move;
- the highest stress, where it is, whether to believe it, how far the part moves, and the reactions that balance the loads;
- a result that's never read as current once an edit has made it old;
- then the part's natural frequencies.

**Exit tests:**

- **The bracket over MCP,** a recorded session from its `spec.md`, as M4.9's is (the design, 16.4). Held by a roller, it's told of two slides and a turn. Fixed and run with a sharp corner, it's told of the corner by the edge's name. Filleted by that name, its old result reads as outdated, and the new one has no such warning. By hand:
  - the reactions are 500 N up and, about the origin, 10 and −17.4392 N·m, both runs;
  - the stress on the base's top, 40 mm in from its free end, is 47.7 MPa, within 5%.
- **The answers by hand,** through the real workers on both checked platforms, every row of the design's 16.1: exact cases to rounding, smooth ones at two sizes with the finer's error at most half the coarser's, NAFEMS LE10 within 2.5%, and a singular corner that rises as it should.
- **The oracle:** FreeCAD 1.1.3 on the same mesh writes a deck that means the same, and answers within about 10⁻⁵, but for the three differences the design lists, each with its right answer by hand.
- **Nothing wrong reads as right:** every deck of the solver study's that `ccx` finishes and gets wrong is an error here.
- **Determinism,** as the maintainer answers invariant 5: a reference of bits on both platforms, or of values within a stated bound.
- **Frequencies:** 1,288.95, 3,866.85, and 6,444.75 Hz for a bar held at one end; one free motion named and 2,577.90 Hz above it for the same bar let go; 828.94 Hz within 1% for a cantilever.
- **In the app,** from the approved prototype: the bracket's study made through the UI alone leaves the text the MCP session's did, but for its IDs.
- **By hand:** the maintainer runs a study of a part of his own, recorded in a walkthrough.
- **Review:** the council approves with `/adversarial-review --milestone`.

## The order

**The risk first, and it needs no document.** SIM.1 to SIM.6 build the whole road from a body's shape to a stress, driven by tests. They settle every number the design waits on, and touch no format. Two of them bring protected files, SIM.3's golden decks and SIM.6's cases, approved as any are.

**The document second,** once he has agreed to invariants 6 and 7's words and has seen the format.

**The commands and MCP third,** static stress whole before frequencies begin.

**The app last,** after he approves the prototype.

Steps on different sides of the road can run at once: SIM.2 beside SIM.4, SIM.3 beside both.

## Steps

Each is one branch and one PR. A capability lands as a command, with its contract and its MCP tool, before any UI uses it.

| Step | Needs | Builds | Done when |
|---|---|---|---|
| **SIM.1** The solver built | The solver study merged | **`pixi run ccx`:** CalculiX 2.24 from its tag's commit, SPOOLES, ARPACK, and the reference BLAS and LAPACK, by the recipe's clang and a pinned gfortran, on one thread, linked with the `libm` shim; conda-forge's patches to both, each listed; `cubtri.f` left out; builds shared between checkouts as OCCT's are, and CI's cache with them. Its sources, or an offer of them, and its licences beside it. The import check extended to it. ARCHITECTURE.md's recipe gains the Fortran compiler, a line for the maintainer's veto | **The solver study's decks** (tests/simulation) give the answers it lists, on both platforms. **A frequency deck gives frequencies above 0,** since one build passed every static deck and gave 0 for every mode. **Run twice, the same bytes;** Linux against macOS compared and written down (W4). The import check passes, or names the calls that differ |
| **SIM.2** The simulation worker | SIM.1's program, for its last test alone | **`silico-simulation`,** a crate that links nothing, with `silico-simulation-worker`; `Op::Solve`; and the core's client: the private directory made and removed, the process group killed whole, the cleared environment, `solve_seconds`, `solve_memory_bytes`, and what `ccx` holds sampled with its swapped and compressed pages. `ccx` found beside the workers | **With a small program in `ccx`'s place:** one that sleeps, one that takes memory past a small bound, one that ends by a signal, one that writes half a file; each its own error, no process and no directory left behind, on both platforms. The core killed: `ccx` gone. **How the footprint is read** needs no `unsafe` of Silico's, or the maintainer is asked, since invariant 8 names the exceptions |
| **SIM.3** The deck, and reading it back | Nothing | **In the core, pure:** the deck's writer, its numbers, a roller's rows at a slant; the reader of `ccx`'s movements in doubles; the strain, the stress, each node's internal force; the averaging; the balance. `tests/golden/simulation/`: small meshes, their decks, and `ccx`'s recordings | **By hand:** a deck of one element, byte for byte; the numbers at 20 and 21 characters; three distinct shears; bending on two elements; a flat facet's corners 0 and midnodes a third. **FreeCAD's** node orders and its result node (docs/ports/fem.md, 7.4). **Hostile:** a recording cut short at every record, a value not finite, a node missing or moved by a bit: each an error, no panic |
| **SIM.4** The mesh worker | The mesher study's choice (W1) and sizes (W2, W3) | **The mesher built by the recipe,** as OCCT is; `silico-mesh-worker`; `Op::Mesh`; its client with `mesh_seconds`; the core's checks of a mesh, the straightening, and the cap; the edges' pieces (W12) | **Every face's facets** lie on that face, on the bracket, the plate, the enclosure, and NIST's parts, checked against the kernel. **A folded element** made by hand straightened, and one that can't be refused. **Netgen's failures as they were measured:** a cone to its apex, and a hang, each its own error. **At the cap,** the reply, the deck, and a results file fit a frame (W8). **Determinism:** the same bytes on both platforms |
| **SIM.5** Loads, fixtures, and what holds a body | SIM.3 | **In the core, pure:** a face's share, its weights, its nodes' forces; pressure and gravity; what a node is held along; the check of the six motions; the reactions, their sharing, and their moments about a point. No document yet: its input is the body's description and typed values | **Each force's sum and moment,** by hand, on flat and curved faces. **Each motion left free in turn,** named; two rollers a hair apart, and three round a corner. **A node on two fixtures** shared by the design's rule |
| **SIM.6** The whole road, beneath the document | SIM.1 to SIM.5 | **`cases.json`:** the answers by hand with their formulas, kinds, and bounds, run through the real workers. **The balance's limit** (W5), **the holding angle** (W6), and whether the core's stresses balance `ccx`'s own system to rounding (W9) set from what they show. The reference, by the maintainer's answer on invariant 5 | **The exit test's answers by hand.** Rollers turned 30° give the bar's own answers. The solver study's decks that finish and are wrong, each an error. **If W9 fails,** the step stops, takes the design's way back, and says so |
| **SIM.7** The study in the document | **Invariants 6 and 7 agreed;** the format seen by the maintainer; QM.1, QM.2, and QM.5's `Force` and `Stress` | **`studies`,** a static study read, written, and checked by the gate; `Acceleration`; `outline`, `diff`, `text`, `undo`; `set_field` and `remove_feature` by a study's ID; `broken`, and `bodies` in `rewired`; parameters' readers and the sketch edits' lists. The schema | **A document with studies** byte for byte, and every golden document unchanged. **Each refusal** in the design's 10.1's words. **Edits:** each row of its 1.9, and undo of each byte for byte |
| **SIM.8** The study read, and its adders | SIM.5, SIM.7; M7.5's tools and the tool list's first trim | **At the rebuild,** each name found or broken, with no new kernel work; **`study`** with its setup, `stops`, warnings, and free motions; **`add_study`** and **`study_add`**, which answer it; their tools; a study's problems in `check` | **Each row of the design's 10.2 and 10.3.** A face removed, suppressed, and brought back. A study half set up says nothing in `check`. A part's check asks no worker. The tools within the design's bytes |
| **SIM.9** Runs | SIM.6, SIM.8 | **`run_study`,** with and without `solve`; one run at a time; `status.runs`; `cancel` by study; the result in the read, with its reactions and its safety factor; `.silico-cache/studies/`, its key, its bound; `result`, `outdated`, and what changed; `read_logs` by study; the server refusing to start without every worker | **On a fake mesher and solver:** a wait that ends and is taken up again; an edit during a run; each thing that stops one; a result found again after undo, after the file is closed and opened, and after a rename lost. **Never stale as current:** each input changed in turn gives `outdated` and names it; a note or a name changes nothing. **On the real workers,** the bracket's reactions |
| **SIM.10** Which numbers to doubt | SIM.9 | **`Op::EdgeSides`** in the kernel; `stress_at_corner`, `stress_at_fixture`, `stress_past_yield`, `movement_large`; `points`; the elements' own range; and what the answers by hand say of `mesh_coarse` (W13) | **A sharp corner** warned of by its edge's name, and gone once filleted; an outer edge and a smooth join never warned of; a fixed face's edge warned of, a roller's not. **A probe** at 100 MPa in the bar, and at 300 MPa halfway along a cantilever |
| **SIM.11** Views, and the deck | SIM.9 | **`study_shape`; `render`'s `study`;** `export` with `inp` | **By pixel:** the bar one colour; the cylinder's bore its scale's end; an outdated result dimmed. The deck exported is the one solved, byte for byte, and `ccx` runs it alone |
| **SIM.12** The CLI, and the done test | SIM.10, SIM.11, QM.4 | **`silico study`;** docs/cli.md and docs/mcp.md; the sentence in the server's `instructions`; the recorded session | **The exit test's MCP session,** recorded and live. **The CLI's** exit codes and its line a study |
| **SIM.13** FreeCAD as the oracle | SIM.9 | **`tests/oracle/studies/`** and the harness: Silico's mesh and its skin given to headless FreeCAD, the two decks compared as what they mean, then the answers | **The exit test's oracle half,** the differences listed with both answers |
| **SIM.14** Natural frequencies | SIM.12 | **`frequency`** in the document, the deck, the reader of eigenvalues and shapes (W14), the free motions apart, a mode's scale and `near`, a mode in `study`, `study_shape`, and `render`; the tools and the sentence widened | **The exit test's frequencies;** τ set (W7). A `loads` refused in the design's words. FreeCAD's frequencies on the same mesh |
| **SIM.15** The prototype, brought to the design | The maintainer's review of #782 | **The approved prototype** says *Roller*, and shows the design's codes and what a run answers; the frequencies' screens drawn | His approval, recorded in its notes |
| **SIM.16** The app | SIM.12, SIM.15; in the GPUI app, its shell and dialogs (docs/design/gpui-port.md) | The workspace, in as many PRs as its parts need, planned once the prototype is approved: the browser and the check; the dialogs; runs; results and their legend; probes; frequencies | **The exit test's app half,** through the app's own test platform |
| **SIM.17** The walkthrough, and the review | SIM.16 | His part, by hand; the milestone review | His run, recorded; the council's approval |

**After this plan,** each with a design of its own: contacts and the joint design's levels 1, 2, and 4 (its BJ steps give the joint); sizes on named faces; heat; preloaded frequencies.

## What earlier work leaves

- **The STEP worker** (`step_worker.rs`) is started for each job and stopped after it, which both new workers are. It's killed by process ID, which SIM.2 can't be.
- **A study needs almost nothing new of the kernel.** Each face's type, normal, and area, and each edge's curve, are described at every rebuild already. `Op::EdgeSides` is the one addition.
- **A fillet's edges** show how a stored name is found again or broken (`references`), and a joint's errors, how a thing beside the timeline reports its own.
- **`meshes`** packs triangles with named faces and has `held`; `study_shape` is the same with values.
- **The cache's directory handles, seals, and eviction** serve a second directory. Its scan walks two-digit directories alone, so neither sees the other's.
- **`cancel`, `status`, and published reads** have the forms that runs widen.
- **The tool list is full.** With M7.5's open pull requests it's 11 bytes under 180,000. Every tool here waits for that and for the first trim. The drafts come to 12,319 bytes of simulation's 20,000 (the design, 12.7).
- **tests/simulation/** (the solver study's branch) has its decks, its hand answers, and a reader of `ccx`'s doubles in Python, which SIM.3's can be checked against.

## Risks

| Risk | What would show it | Then |
|---|---|---|
| **The solver differs between platforms** | W4, SIM.1 | Invariant 5's (b), as the design is written to hold; expected values within a bound |
| **The core's stresses don't balance `ccx`'s system** | W9, SIM.6's first case | `ccx`'s own stresses at seven digits, and five digits shown |
| **The mesher refuses real parts,** or folds more elements than straightening can mend | Its full run on some 320 shapes; SIM.4 on NIST's | The other mesher, behind the same request; or a pass of the skin first, which names the face |
| **A real part is too slow or too large on one thread** | SIM.9 on NIST's parts, at the automatic size | A larger size says so; a faster solver later, once its frequencies are right |
| **A fixed face's edge hides the real peak** | The done test's second run | `stress_at_fixture` says it; `points` reads elsewhere |
| **Agents spend their tools badly** | The live run | The words of the tools, inside their bytes |

## For the maintainer

1. **Invariants 6 and 7:** a study stands beside the timeline. The words are in the design's opening and in the board's report `beside-the-timeline`. SIM.7 waits for them.
2. **Invariant 5:** whether the mesh and the solve must repeat to the bit on every platform. It waits for W4; SIM.6 needs the answer, and either is planned for.
3. **To know, not to answer:** SIM.1 adds a Fortran compiler to the deterministic recipe, and the steps after it two workers to ARCHITECTURE.md's process model.
4. **The format** (the design, section 1), before SIM.7.
5. **The prototype,** before SIM.16. Its button changes to *Roller*.
6. **Shipping CalculiX:** GPL code, as a program of its own beside Silico's, with its source. A line from its author on *version 2 or later* would settle a doubt; a draft for the maintainer to send is offered in the solver study.
7. **A study's highest stress in the document,** as a fingerprint is, so a reviewer sees it move. The design leaves it out until 2 is answered. After the first release it costs a format version.
8. **Protected files:** the design's section 17, each with its step.

## Decided

Fable, 2026-12-24, in six sets, the maintainer's veto open on each: the document; what a study means and its errors; the mesh, the deck, and the solve; runs, results, and tools; frequencies, connections, and tests; and, on measurements that came after, the stresses' source and the limits. They're in the design's section 19, each with what undoes it, beside the eleven points settled in writing it.
