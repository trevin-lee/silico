# Determinism tests

Can OCCT produce bit-identical results on every machine? Silico stores models as feature timelines and rebuilds them, so it needs to. An experiment in October 2026 answered yes, with the recipe now in ARCHITECTURE.md's *Deterministic kernel* and built by `third_party/occt/build.sh`. Its stress test is `pixi run stress`: run it on every OCCT upgrade, every patch change, and every toolchain change. `stress-reference.json` is the reference every run must match byte for byte; it's protected (CLAUDE.md), and changes only deliberately, when a kernel change moves results.

## What it measures

- `probe.cpp` (removed; in git history up to c8afc82): 12 fixed operations plus direct tests of 10 math library functions. It gave the early "probe" results below; the stress test superseded it.
- `stress.cpp`: 605 randomized operations across 11 kinds: booleans of curved and rotated primitives, fillets, chamfers, shells, offsets, revolves, B-spline prisms, lofts, pipe sweeps, and meshes. Inputs come from an integer-only seeded generator, so they're identical everywhere without touching a math library. Then 60 helices, `helix000` to `helix059` (below), and the sweeps.
- `check-helix-hand.py`: the helices' volumes by hand, from each case's own numbers. `pixi run stress` runs it on the first run's output.
- `freecad-helix-probe.py`: the helices built by FreeCAD 1.1.3's PartDesign, for the generator's sizes.
- The sweeps (M6.S1, docs/ports/sweep.md), after the helices, swept by the kernel's own recipe (`crates/silico-kernel/cpp/sweep.h`; the profile's loops and the path built by the kernel's own wire builder, `crates/silico-kernel/cpp/wire.h`, as `make_faces` builds a profile's): one `BRepOffsetAPI_MakePipeShell` for each of the profile's loops, set up as FreeCAD 1.1.3's PartDesign Pipe sets it, its ends faced on the wires the makers end on, the solid assembled from the faces. First the port note's 23 probed rows by name (`sweep_S1` to `sweep_S23`, among them the ones the core refuses and the one OCCT builds wrong) and 8 probes at the edges of the core's rules (`sweep_S12b_past`, `sweep_S12b_split`, `sweep_S12_vertex_on_axis`, `sweep_S13_fixed_back`, `sweep_S13_fixed_past`, `sweep_S13_fixed_loop`, `sweep_S13_fixed_shallow`, `sweep_S5_fixed`), then 100 randomized ones (`sweep000` to `sweep099`, each from its own seed, 2^32 past the last and 2^50 past the first case's): circles, rectangles, triangles, slots, and rounded rectangles, half with a hole, along open paths of one to four lines and tangent arcs from the profile's plane (the profile about the path's start or beside it, the path square to the plane or at an angle, leaving it either way) and closed paths (a circle, a stadium, a rounded rectangle) crossing it inside the profile; `follow` and `fixed`; some arcs too tight for the profile. Each entry writes its geometry as exact bits, where OCCT placed each loop on the path, whether the loops were reversed to face outward, and which profile edge and path curve each face came from. No math function but `sqrt` is called: angles turn by the rational parametrization, and an arc's parameters are OCCT's. The lines come after the helices', each starting with its comma, so adding them left every earlier line of the reference as it was.
- `check-sweep-hand.py`: the sweeps' values by hand, from each entry's geometry alone. It applies the core's rules (an arc too tight for the profile carried along it, or touching it at a corner or along an edge; a `fixed` path that turns back toward the profile's plane or runs along it, so every closed one), and they must refuse exactly the randomized sweeps it lists and the probes the note refuses. Every sweep they take must be valid, not inside out, have its volume by Green's theorem, Pappus, and Cavalieri to 1e-7 (and, along a line, its centre of mass), a wall for each profile edge and path curve (each from one of each, by OCCT's history) and two ends on an open path, and each loop placed where the core would place it; each probe the port note builds must have the note's volume, and each it refuses the note's verdict. The verdicts of the sweeps the rules refuse are counted. `pixi run stress` runs it on the first run's output.

- `stress.cpp`'s lofts, after the sweeps (M6.L1, docs/ports/loft.md): the loft as Silico's kernel builds it (`crates/silico-kernel/cpp/loft.h`, which the stress test includes: `BRepOffsetAPI_ThruSections` with maximum degree 5 and OCCT's matching off, a hole lofted on its own and joined by new end faces, or as a cavity in a closed loft), on wires cut as the core's matching cuts them. Fixed lofts (`loft_<row>`: frusta, a square to a circle at several turns, a point first or last, holes, closed rings with and without holes, TestLoft's cases, seven and eight smoothed sections, one row for each input the recipe refuses, and six that OCCT fails past its checks) and 60 random ones (`loft000` to `loft059`, seeded apart from the 605: parallel planes, tilted planes, points, closed rings, holes; ruled or smoothed), then one more fixed loft added after them, `loft_D3`, the hole's loft not done on its own. Each leads its line with its comma, so the earlier lines stay byte for byte as they were. `check-loft-hand.py` holds each fixed loft to its volume worked by hand (FreeCAD's for three smoothed lofts that have no closed form), its faces, edges, and vertices, its end faces to their centres, and each refused one to its whole words; and every random loft to a valid solid.
- The drafts (OCCT's `BRepOffsetAPI_DraftAngle`, M6.14, docs/ports/draft.md, §8), after the lofts, each made by the kernel's own recipe (`crates/silico-kernel/cpp/draft.h`, which the stress test includes, as the bridge does: one `BRepOffsetAPI_DraftAngle`, the faces added in increasing order with OCCT's tangent propagation on, none after one OCCT refuses, the faces the adds reached read, and the build; the harness gives it no face that comes to a point, so it never stops before the build): the port note's 32 probes, each named by its row (`draft_A`): section 2's rows, and E6, the six-face case of FreeCAD's `makeElementDraftTopoShapes` (sections 5 and 7.7); OCCT's own draft tests `G8` and `K7` (`draft_occt_G8`, `draft_occt_K7`, from `tests/draft/angle/`), which its suite marks as differing between platforms (`TODO OCC22803 Linux Windows`): a revolved body under a Bezier cap fused with a revolved quadrilateral, and a torus fused with a cone, each drafting the face DRAW's `nexplode` numbers 4; 44 random ones, `draft000` to `draft043` (a turned box's sides, a cylinder's side, a box's filleted vertical edges and the faces they join, a box's hole walls); and 24 harder random ones, `draft_hard000` to `draft_hard023` (a box's sides at angles about OCCT's limit for faces that meet, so some are refused; a box with a cylinder fused on its top, its sides and the cylinder drafted together; a torus fused with a cone, one face drafted, most of them refused). Each built draft adds its history (each input face's, edge's, and vertex's image in the result, by `ModifiedShape`) and the faces OCCT drafted (those `Generated` gives a face); each refused one, the step OCCT refused at, its status, and the element it blamed. The trig values the drafts need are written as constants, since the harness mustn't import platform math. Each random draft has its own seed, a million past the last and the first 2^44 past `Rng{0}`, apart from every earlier case's, helix's, sweep's, and loft's. The drafts' lines come after the lofts', each starting with its comma, so adding them left every earlier line of the reference byte for byte as it was.
- `check-draft-hand.py`: the drafts' values by hand. Each probe's solid is worked out from where its drafted faces end up (a frustum's sections, a wedge's, a polygon's moments), and its volume, centre of mass, and bounding box must match the run's to 1e-6, and it must be valid (D2's invalid wedge, invalid); each volume must also be the port note's, worked out another way; each draft that changes nothing (M, below OCCT's floor, and T2, a face already at its angle) must keep every element and draft no face; each refusal must be the note's exactly: the step, the status, and the element OCCT blamed; and every probe and random draft built must map its elements one for one, the rule the kernel's draft holds (decision 5), and the harder drafts' that do are counted. `pixi run stress` runs it on the first run's output.

Every result is written as exact bits: volume, area, centre of mass, bounding box, topology counts, validity, a hash of all vertex coordinates, and a hash of the `BinTools` dump. Failures are compared by exception type and message. `compare-stress.py` compares two outputs case by case.

## Findings

The experiment ran on OCCT 8.0.1, the release Silico pinned first. Each row adds to the one above it.

| OCCT build | Stress test: 10 runs on one Mac | macOS ARM vs x86 |
|---|---|---|
| Stock 8.0.1 (conda-forge) | not measured | probe: 6 of 22 |
| + built from source with `-ffp-contract=off` | not measured | probe: 8 of 22 |
| + Rust `libm` shim in place of the platform math library | 0 of 9 matched the first | probe: 22 of 22; stress: 573 of 605 |
| + upstream PR #1600 (the adopted recipe) | **9 of 9 matched the first** | **stress: 605 of 605** |

The adopted recipe was also built on Linux x86 (Ryzen 9950X3D, Debian 13, clang 21.1.8 from pixi): 3 of 3 repeat runs identical and **605 of 605 identical to macOS ARM**. The same 47 cases fail on every build, with identical error messages, including genuinely stock conda-forge OCCT 8.0.1, so the recipe changes no outcomes.

### OCCT 7.9.3

In M1.5 Silico moved to OCCT 7.9.3, the release its FreeCAD oracle runs (8.0.1 has a boolean regression 7.9.3 doesn't: docs/ports/booleans.md). PR #1600 is backported to 7.9.3's source layout. With the same recipe:

- 10 of 10 runs on macOS ARM are byte-identical.
- 3 of 3 runs on Linux x86 (a 32-core Proxmox host, clang 21.1.8 from pixi) are identical, and **605 of 605 identical to macOS ARM**.
- The same 47 cases fail as on stock conda-forge OCCT 7.9.3, with identical messages (the recipe build is bit-identical to stock on 78 of 605 cases, the rest differing in the last bits, as expected).
- The 102 drafts (M6.14, 2026-12-12): 10 of 10 runs byte-identical on macOS ARM and on Linux x86, and the same on both, OCCT's `G8` and `K7` among them (each built and invalid on both, identically). They weren't compared with stock OCCT.
- Against the 8.0.1 reference, 294 of 605 cases are bit-identical: most others differ in the last bits, and a few shells and offsets differ outright, as the releases' algorithms do.

The committed `stress-reference.json` is the 7.9.3 output, byte-identical on both platforms. macOS x86 wasn't rerun for 7.9.3.

What caused each difference:

1. **Fused multiply-add.** Compilers fuse `a*b+c` on ARM but not on generic x86. `-ffp-contract=off` stops it.
2. **Platform math libraries.** Apple's ARM and x86 `sin`, `exp`, `pow` and others disagree in the last bit, and so do macOS and glibc. The shim (now `third_party/occt/libm-shim/`) replaces them with the pure-Rust `libm` crate, which is the same code everywhere. `third_party/occt/scripts/check-math-imports.sh` fails if any library still imports an inexact platform math function. It's an allowlist, because compilers introduce calls nobody wrote (`pow(10, x)` becomes `__exp10` on macOS).
3. **Address-dependent iteration.** `BRepOffset_MakeOffset::BuildOffsetByArc` iterated a map hashed by `TShape` address, so arc-join offsets changed from run to run even on one machine. Upstream PR #1600 fixes it, and Silico carries it as `third_party/occt/patches/0001`.
4. **Build-time folding**, found in the M0.2 review. When a math call's argument is constant, clang computes the result while compiling, using the build machine's own math library: the shim is bypassed and no import is left for the check to see. A reviewer showed `pow(10, -20)` giving different bits folded and at run time. `-fmath-errno` with `-fno-builtin-<fn>` for each inexact function stops it (the exact recipe is in ARCHITECTURE.md), and `third_party/occt/scripts/fold-canary.sh` fails the build if folding ever returns. No OCCT call site was diverging yet.

The recipe's cost against stock OCCT on the stress test is recorded in ARCHITECTURE.md (about 6% after the M0.2 review; the first version of the recipe cost about 15%).

## Helices

A helix (docs/ports/helix.md) runs code no other case does: a surface of revolution of a Bezier, 2D curves on it, `BRepLib::BuildCurves3d`'s approximation, `MakePipe` with the `GeomFill_IsFrenet` trihedron, `ShapeFix_ShapeTolerance::LimitTolerance`, and `ShapeFix_Solid`. So 60 are built after the 605 cases, by the kernel's own recipe, `crates/silico-kernel/cpp/helix.h`, which the kernel's request (Helix 2) will include (FreeCAD 1.1.3's angle-0 helix, the axis's point moved to the profile's height).

- **What they are.** Each has its own seed, a million past the last, since `Rng{n}`'s stream is `Rng{n - 1}`'s a step on. A profile lies in a half-plane of a random frame, 1 to 50 from its axis and at least 0.5 across the axis and along it: a disc, a rectangle, or a triangle. It's swept 0 to 30 turns (three lone ones, a disc, a triangle, and a rectangle, under one turn), the last five cases 45, 64, 80, 99, and 100 (the gate's cap), a whole or part last turn, either hand, either direction, the pitch above the profile's span (or anything under one turn), the kernel's axis point up to 30 off the profile's height. Half are rectangles straddling a coaxial cylinder's radius, fused with it or cut from it, set up by the kernel's own `crates/silico-kernel/cpp/boolean.h` (FreeCAD's automatic fuzzy value, single-threaded), the cylinder's seam in the profile's half-plane or anywhere about the axis.
- **What's written.** Each entry is the usual summary, the result's number of solids, and its case's numbers as exact bits. Each line leads with its comma, so adding them left every earlier line of the reference byte for byte as it was.
- **What's checked by hand.** `check-helix-hand.py` works each volume out by Pappus from the case's numbers, never from OCCT's measures. A helix alone must come within 1e-5 of its volume, and have the faces, edges, and vertices of an edge a turn. A volume can't tell the hand, the direction, or the pitch, so a helix alone must also have its centre of mass by hand, within 1e-5 of its box's diagonal. A fused or cut one must come within 1e-4 of its helix's own volume: the cylinder plus or less the helix's sweep of the part inside it, a sixteenth of the helix at least, so a boolean that does nothing fails. Each must be one valid solid.
- **The sizes, probed on FreeCAD 1.1.3** (2026-12-12, the CI VM). `freecad-helix-probe.py` builds each case with PartDesign's AdditiveHelix or SubtractiveHelix, in pitch-and-turns mode, its sketch's origin at the profile's height. All 60 are valid single solids with Silico's counts, within their bounds, and FreeCAD's centre of mass lies within 4e-6 of the diagonal of Silico's (7e-7 for every helix alone), so FreeCAD's `LeftHanded` and `Reversed` mean what the kernel's hand and direction do:

  | | Silico, worst | FreeCAD, worst |
  |---|---|---|
  | Alone, of the volume | 8.0e-7 | 5.8e-6 |
  | Fused, of the helix's volume | 1.2e-5 | 1.5e-5 |
  | Cut, of the helix's volume | 2.6e-6 | 2.6e-6 |

  The floors come from that probe and from 800 more lone helices of Silico's. The sweep's surfaces lie up to about 3e-6 off their own, which is more than 1e-5 of a profile nearer the axis than 1 or thinner than 0.5. FreeCAD erred the same way: 1.8e-5 for a triangle 0.4 across at radius 0.7, on both. Within the floors, the worst of 400 was 4.4e-6.
- **The time.** On the CI VM a run takes 50 s, 34 s of it the helices, most of that the fused and cut ones (FreeCAD takes 4.3 s for the cut of 100 turns alone).

## Lofts

The kernel's loft (docs/ports/loft.md) is built after the sweeps by its own recipe, `crates/silico-kernel/cpp/loft.h`, which the kernel's request (M6.L2) will include.

- **What they are.** 58 fixed lofts and 60 random ones, seeded apart from the helices and the sweeps. The fixed ones: lofts with values worked by hand (squares, circles, a square to a circle and turned through OCCT's snap, points first and last, holes, closed ruled rings with and without holes, TestLoft's cases), three smoothed ones at FreeCAD's volumes (S7s and S8s pin the maximum degree, 5), and 28 refused: the two smoothed closed lofts, one for each of the recipe's checks, and six OCCT fails past them (three not done, three ends without their faces). Of the not done, D3 is the hole's loft failing on its own, its outer loops' built (chain 1): two faces with holes, on z = 0 and on the plane through the x axis tilted to (0, 3, 4), the hole's last edge on the x axis in both, so its wall between them has no width; written after the random lofts, so no earlier line moved. The random ones: two to four sections, parallel or tilted, a point first or last, closed and ruled rings, a hole, on wires cut as the core's matching cuts them.
- **What's checked by hand.** `check-loft-hand.py`: every built fixed loft at its volume (by hand, or FreeCAD's), its faces, edges, and vertices, and its end faces' centres, every end face one of the solid's; every refusal by its whole words; every random loft a valid solid of positive volume.
- **The bytes.** The 117 lofts before D3 gave the same bytes in 10 of 10 runs on Linux x86 (the CI VM) and in 10 of 10 on macOS ARM, and the two platforms the same bytes; every earlier line is unchanged. With D3, the 118 did again, in 10 of 10 runs on Linux x86 (talos) and in 10 of 10 on macOS ARM, the two platforms the same bytes, every earlier line unchanged. They take about 3 s of a run.

## STEP files

A STEP file is read (docs/ports/step-import.md) by OCCT's parser, its transfer, and its healing, none of which another case runs, and healing goes through maps keyed by address (`ShapeFix_Shell`, `ShapeFix_Solid`'s `CollectSolids`, `ShapeFix_Wireframe`). So 54 are read after the drafts, by the STEP worker's own recipe, `crates/silico-kernel/cpp/step_read.h`.

- **What they are.** Each a shape OCCT's writer writes in memory, set as Silico's export sets it. 14 fixed: a box in millimetres, inches, and metres; a pin, a ball, and a drilled plate; three solids of one part; a cube placed 16 times by nested assemblies; a cube with 27 voids, and the same with half its voids' shells turned out; eight cubes that meet along edges in one shell, and 27 cells that share walls in one, each with a whole cube after it; a cube with a face missing between two whole ones; and a cube with loose elements beside it. And 40 random: the stress test's own operations but its meshes, four of each, seeded apart (2^45 on) from every case before them.
- **What's written.** The usual summary of the solids that came, together and in their order, so the hash of their bytes holds their order; which of the file's solids each is; what each that isn't one solid came as; what's in no solid; the hash of the solids' bytes together, each settled in its own frame as the worker settles it; and the volume that was written, whether it was valid, and its solids.
- **What's checked by hand.** `check-step-hand.py`: each fixed file's volume, area, centre, box, and counts by hand, and each random one that writes a valid solid (32 of them) read back as one, valid, of the volume written, to its area times 1e-8 mm: healing moves faces within the kernel's tolerance, 1e-7 mm, and the farthest they went, on average over a solid, is 6.1e-9.

## Diagnostics

`diagnostics/occt-serial-hash.patch` hashes every handle and shape by a creation-order serial number instead of an address. It's written against OCCT 8.0.1's source layout (`src/FoundationClasses/TKernel/...`); rebase it onto 7.9.3's (`src/Standard/...`) before the sweep. It was the experiment's first fix for finding 3 and isn't used in builds. It's kept for a planned *scrambled hash* sweep: build OCCT with a deliberately different hash and rerun the stress test, so any other algorithm that depends on hash order shows up.

Developing it surfaced an undocumented OCCT behaviour. Upstream's `std::hash<TopoDS_Shape>` for located shapes hashes the `TShape`'s first bytes (its vtable pointer) rather than its address. `BRepTools_Quilt` (used by revolves, prisms and pipes) depends on that, and fails with `Standard_NoSuchObject` if located shapes are hashed by `TShape` identity. The diagnostic patch keeps upstream's behaviour for located shapes. The root cause is still open.

## Rerunning

```bash
pixi run stress    # builds OCCT if needed, then 10 runs, each byte-identical to the reference
```

This works on macOS ARM and Linux x86. For a run-by-run comparison, use `compare-stress.py <reference> <run>`. `diagnostics/` holds the serial-hash patch.

The experiment's original one-off scripts (macOS x86 builds under Rosetta, a self-contained Linux runner, the first `detmath` shim) are in git history, under `experiments/deterministic-kernel/`. They were removed once `third_party/occt/` replaced them, so there's only one way to build OCCT.

## Not covered

- The corpus is 605 cases, 60 helices, 131 sweeps, 118 lofts, 102 drafts, and 54 STEP files, not all of OCCT. The math-import check covers code paths it doesn't reach.
- PlaneGCS, OndselSolver and the `cxx` shim get the same treatment and their own stress tests when they're built (M3 and later).
- Windows is untested.

## The oracle cases' reference

`oracle-reference.json` holds digests of every oracle case and the suite's generated ones, as Silico builds them: the B-rep, the history of the last operation, the topology of its result, the summary, the FreeCAD-style measures, and the mesh (`crates/silico-oracle/tests/determinism.rs`); and, for each measure case (`tests/oracle/measures/`), the core's answer as the command API writes it, its witness's points included. Each entry is recorded on one platform, the Mac or Linux, and checked on both, on Linux by the gate and on macOS ARM by `.github/workflows/determinism-macos.yml`, so both build every case bit for bit alike. It's protected: re-record it only with the maintainer's agreement (`SILICO_DETERMINISM_RECORD=1`).

## The bolted joints' reference

`joint-reference.json` holds the strength of 256 generated bolted joints, as `silico_core::bolted` works it out (`crates/silico-core/src/bolted/reference.rs`): a line a joint, each number by its bits, null where the joint leaves out what it needs, and each check with its value and its limit, in the order they're given. It was written on Linux x86, and the gate checks it there and determinism-macos.yml on macOS ARM. What the numbers should be is another test's, against joints worked by hand (`bolted/tests.rs`); this one holds the platforms to each other. It's protected as the others are: write it again (`SILICO_WRITE_JOINT_REFERENCE=1`) only for a deliberate change to the arithmetic.
