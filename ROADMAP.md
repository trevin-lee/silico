# Roadmap

The plan is to take the biggest risks first and build headless before the UI. Agents can only test what runs headless, and the UI is where the maintainer's taste and iteration time matter most, so it's built on a core that already works. Until the app exists, tests and agents log geometry to [Rerun](https://rerun.io) as a debug viewer.

Every milestone ends with `/adversarial-review --milestone`, and the council must approve before the next milestone starts.

## Detailed plans

| Milestone | Plan | Status |
|---|---|---|
| M0 – Foundations | [docs/roadmap/m0-foundations.md](docs/roadmap/m0-foundations.md) | Detailed |
| M1 – The kernel layer | [docs/roadmap/m1-kernel.md](docs/roadmap/m1-kernel.md) | Detailed |
| M2 – Document and naming | [docs/roadmap/m2-document-naming.md](docs/roadmap/m2-document-naming.md) | Detailed |
| M3 – Sketcher | [docs/roadmap/m3-sketcher.md](docs/roadmap/m3-sketcher.md) | Detailed |
| M4 – MCP, before any UI | [docs/roadmap/m4-mcp.md](docs/roadmap/m4-mcp.md) | Detailed, with each step as built |
| M5 | This file | Detailed when M4 ends |
| M6 – Modeling features | [docs/roadmap/m6-features.md](docs/roadmap/m6-features.md) | Detailed, under way: its features built, their dialogs waiting on the prototype's; its milestone review approved (2026-12-18; its fixes #704–#722), its milestone mutants run and triaged (2026-12-24: all 19 batches, 5,752 mutants, of whose 89 misses tests now kill 19 and 70 are proved equivalent); it closes once the maintainer settles its close packet |
| M7 – Parameters and expressions | [docs/roadmap/m7-parameters.md](docs/roadmap/m7-parameters.md) | Under way, its decisions taken (Fable, 2026-12-14); M7.1, the language alone, begun ahead of M6's milestone review (Fable, 2026-12-17), and M7.2, parameters in the document, M7.3, expressions in feature fields, and M7.4, expressions in sketch dimensions, are built, all merged after its approval (2026-12-18): M7.1 on 2026-12-18, M7.2 and M7.3 on 2026-12-19, M7.4 on 2026-12-22; M7.5, the parameter commands, on 2026-12-24, and M7.6, MCP and the parametric bracket, on 2026-12-25, are built too; M7.7's oracle is built but for the parametric bracket's variants, M7.6's document; those and M7.8 onward follow |
| The GPUI port | [docs/design/gpui-port.md](docs/design/gpui-port.md) | Decided (Trevin, 2026-12-20); phase 0, the spike and the design, built (#756), its 1x screenshots and a resize recorded at a higher frame rate on a Mac still to run, and the port's steps 1 and 2 (the shared logic, the shell) built after it; the egui app's panes move one PR each, and the egui app removed at parity |
| M8 – Assemblies | [docs/roadmap/m8-assembly.md](docs/roadmap/m8-assembly.md) | Proposed, not scheduled: whether it goes ahead of others is the maintainer's to decide. Its decisions ruled on (Fable, 2026-12-24), the document's format open to his veto. OndselSolver in a worker is the standing rule; the plan compares it, helped until it gives no wrong pose, with a prototype of the core's own (docs/ports/assembly.md), and recommends the core's, on proofs its prototype doesn't pass yet, and OndselSolver if the core's does worse than it on any, as today it would; that choice waits on him |
| STEP import, and several bodies in one part | [docs/roadmap/import-and-bodies.md](docs/roadmap/import-and-bodies.md) | Proposed (2026-12-24), but for its reader (I1), built: its place in the order is the maintainer's to decide |
| Simulation | [docs/roadmap/simulation.md](docs/roadmap/simulation.md) | Proposed (2026-12-24), pulled forward from stage 3 by the maintainer to run beside the milestones; designed in [docs/design/simulation.md](docs/design/simulation.md), and waiting on his answers to its invariants and format |
| FreeCAD file import | [docs/roadmap/freecad-import.md](docs/roadmap/freecad-import.md) | Outline, detailed when its prerequisites exist |
| Sketches held to the model's edges | [docs/ports/external-geometry.md](docs/ports/external-geometry.md#proposed-steps) | Proposed (2026-12-25): its place in the order is the maintainer's to decide |

**How to work through a plan:**
- **One step is one branch and one PR**, sized so the council can review it in one round.
- **Tests come first.** A step's listed tests are its specification. Write them, watch them fail, then implement. The listed tests are the minimum; `/break-it` and the council add more.
- **Expected values come from somewhere independent:** an analytic formula, a hand calculation, or the FreeCAD oracle. Never from the code under test.
- **Plans are refined one milestone at a time.** Near milestones are detailed; later ones stay as outlines until what we learn earlier can shape them. When reality differs from a plan, update the plan in the same PR and say why.

## Stage 1: the vertical slice

The goal: sketch → pad/pocket → fillet/chamfer → recompute with stable names → STEP and 3MF export, all usable from both the UI and MCP.

### M0 – Foundations
Cargo workspace. A pixi toolchain and a deterministic OCCT build from source (7.9.3, its FreeCAD reference's). A local gate (`pixi run gate`) that runs the workspace-lint check, cargo-deny, fmt, clippy, the tests, and a stress run on the committed tree. `tracing` set up, and the structured error type.

**Done when** one end-to-end test passes: Rust sends a request to a worker process, the worker has OCCT build a box and fillet an edge, and the volume that comes back matches FreeCAD's. This proves the process boundary, the `cxx` bridge, and the OCCT build all work together.

### M1 – The kernel layer
Worker pool. Handling for crashes, timeouts, and restarts, and discarding of stale results. Core operations that return history: primitives, extrude, revolve, booleans, fillet, chamfer. The FreeCAD oracle harness (`silico-oracle`).

**Done when** tests that `kill -9` workers mid-operation pass, and oracle tests match FreeCAD for every operation.

### M2 – Document and naming
The JSON timeline, the canonical writer, and the single parse → validate → recompute gate. DAG recompute, the per-feature cache, and fingerprints. The port of topological naming (`ElementMap` and `TopoShapeExpansion`). The CLI commands `silico check`, `silico fmt`, and `silico show`.

**Done when** golden models save and rebuild byte-identically on every platform, and references survive upstream edits or fail loudly.

### M3 – Sketcher
Can run in parallel with M2, except M3.6, which needs M2.7–M2.8. PlaneGCS in a worker, sketch entities and constraints, profile-to-face conversion, and pad, pocket, and revolve driven by sketches.

**Done when** the ported FreeCAD sketcher tests pass, and the latency of interactive drags through the worker has been measured. That measurement settles the IPC transport question.

### M4 – MCP, before any UI
The command API exposed over MCP: transactions, geometry queries that return stable names, measurement, offscreen PNG rendering, and `read_logs`. With it, a check's warnings, which M3 deferred here: M3.2's D2 warning for two curve ends at one place that aren't one point, and M3.3's agreeing redundant constraints, now `check`'s warnings with a third, a feature saved without a fingerprint (docs/design/m4.1-command-api.md, decision 17); `silico fmt --merge-touching`, to join such ends on request (docs/design/m3.2-sketch-format.md, D2), waits for M5's sketch editing.

**Done when** an agent designs a bracket headlessly and exports a printable 3MF.

### M5 – The app
A Fusion-style layout with browser tree, timeline bar, and property panel. A viewport built on `re_renderer` with crisp edges and GPU picking. The core's drag client, with the pool's rules for drags (ARCHITECTURE.md, *Sketches solve in the sketch worker*). The sketch-mode UI. Behavior follows SolidWorks; visuals follow Fusion 360. Sketch points are shared, merged as SolidWorks merges them (docs/design/m3.2-sketch-format.md, D2): drawing from a point shares it; trim, split, delete, and pulling a corner apart create or split shared points explicitly; unmerging is a deliberate act; deleting a curve keeps its neighbours' shared point.

**Done when** the vertical slice works end to end in both the UI and MCP.

The plan, its decisions taken: [docs/roadmap/m5-app.md](docs/roadmap/m5-app.md).

### M7 – Parameters and expressions
Named parameters at the top of the document, and any feature's value or sketch's driving dimension written as an expression over them (`"=width / 2"`), the strings the format reserved for them (docs/design/m2.1-document-format.md). Evaluated in the core on `libm`, checked at the gate before each field's range, and a parameter's edit rebuilding only the features that read it. A command first, so MCP has it before the app; the app's Parameters dialog drawn in the prototype first. Chosen by Fable as the milestone after M6; configurations and design tables stay out (its decision 5).

**Done when** M4.9's bracket, re-driven by parameters over MCP, rebuilds each variant to its volume by hand and to FreeCAD 1.1.3's build, its fillet's edge found by name in each.

The plan, its decisions taken: [docs/roadmap/m7-parameters.md](docs/roadmap/m7-parameters.md).

### The GPUI port
The app moves from egui to GPUI, as gpui-essentials pins it (Zed's gpui 0.3.0) with its components (Trevin, 2026-12-20). Phase 0, built, is a spike (`silico-app-gpui`): a window with the viewport, drawn by silico-render on a wgpu device of its own straight into a native view GPUI shows beneath its content, picking by name, orbited, panned, zoomed, and hovered through GPUI's events, with overlays over it; the timeline from `timeline`; and a test driving it headless on Linux. The shared logic (`silico-ui`) and the shell are built after it, and then the egui app's panes move over one PR each, in the design's order, the egui app shipping until the GPUI app reaches parity, then removed.

**Done when** the GPUI app does everything the egui app does, `slice.rs` among its tests, and the egui app is gone.

### FreeCAD file import
Once M2, M3, refine, and the `import` feature (with a deterministic STEP writer) exist; it doesn't block the slice. Silico opens a FreeCAD `.FCStd` file and saves it as a Silico document, one way: features Silico has become Silico features, checked against the shapes FreeCAD stored, and the rest come in as shapes with no history or are left out, reported. Silico never writes `.FCStd`.

**Done when** each file in a corpus imports as its hand-written table says (what each object becomes: a Silico feature, a stored shape, or left out, and why), and every imported shape matches FreeCAD's own, within the import's tolerance, by FreeCAD's measures and cut against it both ways.

### After the slice: the rest of stage 1
The full feature set (holes, loft, sweep, helix, draft, shell, patterns, mirror), M6 ([docs/roadmap/m6-features.md](docs/roadmap/m6-features.md)). Several bodies in one part, and STEP import ([docs/roadmap/import-and-bodies.md](docs/roadmap/import-and-bodies.md), proposed). Parameters and their UX, M7 (above). Measure. Assembly with OndselSolver, proposed as M8 ([docs/roadmap/m8-assembly.md](docs/roadmap/m8-assembly.md)).

Deferred, not a milestone: **sketch solver quality, maybe later.** Decomposition into rigid clusters in the core, ahead of PlaneGCS; constructive solving with stable root selection; structural degree-of-freedom analysis and minimal-motion drags. The gap to commercial solvers (D-Cubed DCM) is algorithmic, not transport: M3.7 measured the worker's round trip at about 0.05 ms and dense SQP on a 120-link chain at 166 ms per frame.

## Stage 2
Surface modeling, mesh editing, text-to-geometry, and DXF/SVG import into sketches.

## Stage 3
CAM and TechDraw. (FEA was here: see Simulation, above.)
