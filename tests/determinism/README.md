# Determinism tests

Can OCCT produce bit-identical results on every machine? Silico stores models as feature timelines and rebuilds them, so it needs to. An experiment in October 2026 answered yes, with the recipe now in ARCHITECTURE.md's *Deterministic kernel* and built by `third_party/occt/build.sh`. Its stress test is `pixi run stress`: run it on every OCCT upgrade, every patch change, and every toolchain change. `stress-reference.json` is the reference every run must match byte for byte; it's protected (CLAUDE.md), and changes only deliberately, when a kernel change moves results.

## What it measures

- `probe.cpp` (removed; in git history up to c8afc82): 12 fixed operations plus direct tests of 10 math library functions. It gave the early "probe" results below; the stress test superseded it.
- `stress.cpp`: 605 randomized operations across 11 kinds: booleans of curved and rotated primitives, fillets, chamfers, shells, offsets, revolves, B-spline prisms, lofts, pipe sweeps, and meshes. Inputs come from an integer-only seeded generator, so they're identical everywhere without touching a math library.
- The sweeps (M6.S1, docs/ports/sweep.md), after the 605 cases, swept by the kernel's own recipe (`crates/silico-kernel/cpp/sweep.h`; the profile's face built as the kernel's `make_faces` builds it, by the harness's own copy until M6.S2 shares one builder): one `BRepOffsetAPI_MakePipeShell` for each of the profile's loops, set up as FreeCAD 1.1.3's PartDesign Pipe sets it, its ends faced on the wires the makers end on, the solid assembled from the faces. First the port note's 23 probed rows by name (`sweep_S1` to `sweep_S23`, among them the ones the core refuses and the one OCCT builds wrong) and 7 probes at the edges of the core's rules (`sweep_S12b_past`, `sweep_S12_vertex_on_axis`, `sweep_S13_fixed_back`, `sweep_S13_fixed_past`, `sweep_S13_fixed_loop`, `sweep_S13_fixed_shallow`, `sweep_S5_fixed`), then 100 randomized ones (`sweep000` to `sweep099`, each from its own seed, 2^32 past the last and 2^50 past the first case's): circles, rectangles, triangles, slots, and rounded rectangles, half with a hole, along open paths of one to four lines and tangent arcs from the profile's plane (the profile about the path's start or beside it, the path square to the plane or at an angle, leaving it either way) and closed paths (a circle, a stadium, a rounded rectangle) crossing it inside the profile; `follow` and `fixed`; some arcs too tight for the profile. Each entry writes its geometry as exact bits, where OCCT placed each loop on the path, whether the loops were reversed to face outward, and which profile edge and path curve each face came from. No math function but `sqrt` is called: angles turn by the rational parametrization, and an arc's parameters are OCCT's. The lines come after the 605 cases', each starting with its comma, so adding them left every earlier line of the reference as it was.
- `check-sweep-hand.py`: the sweeps' values by hand, from each entry's geometry alone. It applies the core's rules (an arc too tight for the profile carried along it, or touching it at a corner or along an edge; a `fixed` path that turns back toward the profile's plane or runs along it, so every closed one), and they must refuse exactly the randomized sweeps it lists and the probes the note refuses. Every sweep they take must be valid, not inside out, have its volume by Green's theorem, Pappus, and Cavalieri to 1e-7 (and, along a line, its centre of mass), a wall for each profile edge and path curve (each from one of each, by OCCT's history) and two ends on an open path, and each loop placed where the core would place it; each probe the port note builds must have the note's volume, and each it refuses the note's verdict. The verdicts of the sweeps the rules refuse are counted. `pixi run stress` runs it on the first run's output.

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
- Against the 8.0.1 reference, 294 of 605 cases are bit-identical: most others differ in the last bits, and a few shells and offsets differ outright, as the releases' algorithms do.

The committed `stress-reference.json` is the 7.9.3 output, byte-identical on both platforms. macOS x86 wasn't rerun for 7.9.3.

What caused each difference:

1. **Fused multiply-add.** Compilers fuse `a*b+c` on ARM but not on generic x86. `-ffp-contract=off` stops it.
2. **Platform math libraries.** Apple's ARM and x86 `sin`, `exp`, `pow` and others disagree in the last bit, and so do macOS and glibc. The shim (now `third_party/occt/libm-shim/`) replaces them with the pure-Rust `libm` crate, which is the same code everywhere. `third_party/occt/scripts/check-math-imports.sh` fails if any library still imports an inexact platform math function. It's an allowlist, because compilers introduce calls nobody wrote (`pow(10, x)` becomes `__exp10` on macOS).
3. **Address-dependent iteration.** `BRepOffset_MakeOffset::BuildOffsetByArc` iterated a map hashed by `TShape` address, so arc-join offsets changed from run to run even on one machine. Upstream PR #1600 fixes it, and Silico carries it as `third_party/occt/patches/0001`.
4. **Build-time folding**, found in the M0.2 review. When a math call's argument is constant, clang computes the result while compiling, using the build machine's own math library: the shim is bypassed and no import is left for the check to see. A reviewer showed `pow(10, -20)` giving different bits folded and at run time. `-fmath-errno` with `-fno-builtin-<fn>` for each inexact function stops it (the exact recipe is in ARCHITECTURE.md), and `third_party/occt/scripts/fold-canary.sh` fails the build if folding ever returns. No OCCT call site was diverging yet.

The recipe's cost against stock OCCT on the stress test is recorded in ARCHITECTURE.md (about 6% after the M0.2 review; the first version of the recipe cost about 15%).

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

- The corpus is 605 cases and 130 sweeps, not all of OCCT. The math-import check covers code paths it doesn't reach.
- PlaneGCS, OndselSolver and the `cxx` shim get the same treatment and their own stress tests when they're built (M3 and later).
- Windows is untested.

## The oracle cases' reference

`oracle-reference.json` holds digests of every oracle case and the suite's generated ones, as Silico builds them: the B-rep, the history of the last operation, the topology of its result, the summary, the FreeCAD-style measures, and the mesh (`crates/silico-oracle/tests/determinism.rs`); and, for each measure case (`tests/oracle/measures/`), the core's answer as the command API writes it, its witness's points included. It's recorded on the Mac and checked by CI on Linux, so both platforms build every case bit for bit alike. It's protected: re-record it only with the maintainer's agreement (`SILICO_DETERMINISM_RECORD=1`).
