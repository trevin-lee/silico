# Helix

A sketch's profile swept about an axis in its plane while it advances along it: a spring, a coil, a thread, a worm. FreeCAD's PartDesign AdditiveHelix and SubtractiveHelix, Fusion's Coil, and SolidWorks' Helix/Spiral curve with a swept boss or cut. docs/roadmap/m6-features.md puts it last (place 7), with the highest kernel risk, since the stress test holds no helix; M6 holds every feature (the maintainer's decision of 2026-12-12 on its open decision 1). This note says what FreeCAD 1.1.3 does, its edge cases as probed, how deterministic it can be, the fixes in its history, the tests to port, and where SolidWorks and Fusion differ. Section 7 designs the `helix` and `helix_cut` types, the kernel request, the refusals, and the names; *Proposed steps* gives the rows for the M6 plan. **It changes the document's format** (two types, a naming form, and a naming scheme) and **the stress test's protected reference** (by addition), and **its decisions are open** (*Decisions*, at the end), each with a recommendation.

## Sources

- **FreeCAD 1.1.3** (tag `1.1.3`, `145529fe74`), read from the maintainer's clone. FH is `src/Mod/PartDesign/App/FeatureHelix.cpp`, TS `src/Mod/Part/App/TopoShape.cpp`, TH `src/Mod/PartDesign/PartDesignTests/TestHelix.py`; line numbers are 1.1.3's.
- **FreeCAD's main** at `876271d660`, the history's baseline; 1.1 branched at `af2d42a4aa` (2025-11-13).
- **The oracle, FreeCAD 1.1.3,** run headless on the CI VM (`.pixi/envs/oracle/bin/freecadcmd`) on probe scripts of 2026-12-12: additive and subtractive helices of discs, squares, rectangles, and a triangle, sketched on `XZ_Plane` about its V axis (the model's Z) unless a row says otherwise, with `Refine = False`. A claim marked *(1.1.3)* was observed there; its numbers are in section 2's table.
- **OCCT 7.9.3,** FreeCAD 1.1.3's and Silico's (ARCHITECTURE.md), for `BRepOffsetAPI_MakePipe`, `BRepLib::BuildCurves3d`, and `ShapeFix`.
- **The stress test,** `tests/determinism/stress.cpp` and its README, for what it covers.
- **SolidWorks' and Fusion's help,** read on 2026-12-12 into docs/ux/solidworks.md (§5, *Helix and spiral, and swept threads*) and docs/ux/fusion.md (*Coil*).
- docs/design/m3.6-sketch-features.md (S4's names of a sweep, S5's one solid, S6's axis, S7's change of nothing), docs/design/m2.7-naming.md (N9's sources, N12's roles), docs/ports/hole.md (a role in a name), and docs/ports/construction-planes.md (the proportion, decision 6).

## 1. What FreeCAD 1.1.3 does

### The feature (FH)

**Properties.** `Profile` (a sketch, or a face), `ReferenceAxis` (the sketch's `H_Axis`, `V_Axis`, or `N_Axis`, a construction line, an origin axis, or an edge), `Mode`, `Pitch`, `Height`, `Turns`, `Angle`, `Growth`, `LeftHanded`, `Reversed`, `Outside` (a subtractive helix as a common), `Tolerance`, `Refine`. Defaults: pitch 10, height 30, turns 3. Turns are held to [`Precision::Confusion`, `INT_MAX`] and Angle to [−89°, 89°] (`f982112e24`, `965250246a`); Tolerance defaults to 0.1, its minimum 0.1 (`7680872e41`).

**Modes** (FH:230–303): each derives the third value. `pitch-height-angle` (the default) sets Turns = H/P; `pitch-turns-angle` sets Height = T·P; `height-turns-angle` sets Pitch = H/T; `height-turns-growth` replaces the angle by a radial growth per turn (a spiral when the height is 0). In the angle modes Growth = P·tan(Angle).

**Its refusals,** with the commit that added each:

| Message | When | Commit |
|---|---|---|
| "Error: Pitch too small!" / "pitch too small!" | P < Confusion (1e-7) | `59ec3cb141`, `98b52b09d6` |
| "height too small!" | H < Confusion, outside growth mode | `98b52b09d6` |
| "turns too small!" | T < Confusion | `98b52b09d6` |
| "either height or growth must not be zero!" | growth mode, both 0, turns over 1 | `1358cd021f`, `3cff3202ef` |
| "Error: Result is self intersecting" | the profile's centre within Confusion of the axis, and the axis in the sketch's plane (otherwise the radius is taken as 1000) | `59ec3cb141`, `2ba95b3423` |
| "Face must be planar", "No valid sketch or face", "Could not create face from sketch" | the profile | the base class |
| "There is nothing to subtract", "Result has multiple solids", "Result is not a solid" | the boolean | the base class |
| "Adding the helix failed", "Subtracting the helix failed", "Intersecting the helix failed" | OCCT throws in the boolean | `59ec3cb141` |

No check of the result's self-intersection runs in `execute`. The task panel warns "might be self intersecting" where its bounding-box estimate, `safePitch`, exceeds the pitch (FH:648–729; the panel's :286–300), and builds anyway; `e92fbceb7e` words OCCT's "NCollection_IndexedDataMap::FindFromKey" as "Error: helix touches itself". The first edit proposes pitch = 1.1 × the profile's bounding-box diagonal and height = 3 × pitch (`1d0466d6f2`, FH:732–745).

### The path (FH `generateHelixPath`, 530–645; TS `makeSpiralHelix`, 2442–2509)

1. **The start direction:** `start = axis × profileNormal`, or, when that's null (the axis is the profile's normal, the "twisted extrusion" of `169c38622c`), `profileNormal × (1, 2, 3)`, then `× (3, 2, 1)`.
2. **The profile's centre** is its face's bounding-box centre (`BRepBndLib::Add`, gap 0, FH:747–757), not its centroid.
3. **The radius is a hundred times the real one:** `radius = |100 · (center − base) · start|`, the path flipped if it's negative. `2ba95b3423`'s comment: the factor "ensures that profile size is small compared to the curvature of the helix". `radiusTop = radius + H·tan(angle)` (or + T·growth).
4. **The start offset:** `startOffset = 10000 · |(angle ≤ 0 ? center·axis : 0) − base·axis|` ("shift its offset back using the square of the factor", `ea81ce76b4`, #6482; `angle ≤ 0` since `c4528eb3a5`).
5. **`makeSpiralHelix(radius, radiusTop, H, T, breakAtTurn, leftHanded)`:** a Bezier meridian from (r_b, 0, 0) to (r_t, 0, H), revolved about Z into a `Geom_SurfaceOfRevolution`; on it, one 2D line segment a break period, direction (period · 2π, 1/periods), negated in u when left-handed; a last part period only where it's more than `Precision::Confusion` (1e-7) of a period; then `BRepLib::BuildCurves3d(wire, 1e-7 · 1e-6 · (r_b + r_t), C1, max degree 14, 10000 segments)` makes each edge's 3D curve, a B-spline (`7680872e41`, "to avoid #17113"). "1000 periods is an OCCT limit; the 3D curve gets truncated".
6. **The break period** is 1, an edge a turn, when `Angle == 0.` exactly, and 1000 otherwise (FH:361–368, `ffb2ebe4c6`): "breaking the path at each turn prevents an OCC issue", and with an angle "don't break the path or the generated solid is invalid". The path builder tests `fabs(angle) < Confusion` instead (FH:539), so an angle of 1e-9 builds one unbroken path (*(1.1.3)*, H1s below).
7. **Placed:** translated by `startOffset` along Z, turned π about X when `Reversed`, π about Z when flipped, then onto the axis's frame, then by the feature's inverse placement.

**What the factors do.** `MakePipe` moves the profile by the path's Frenet frame relative to its first frame. Along a helix of constant pitch that motion is a screw about the helix's axis, whatever the path's radius or axial offset, so at angle 0 neither factor changes the solid in exact arithmetic *[inferred]*: they change the path's tolerances, and, through the path's bounding box, the result's tolerance floor (step 8). For a cone they make the path's Frenet frame nearly cylindrical, the commit's stated aim. **But the start offset costs precision** *(1.1.3)*: since `355610cfb3` it's measured from the profile's height (before, from the world origin, ×10000 too), so at angle 0 a profile Δ along the axis from the axis's base puts the path 10000 · Δ away, and the B-spline path, built far out, loses digits. H1's disc sketched Δ up `V_Axis` (its base the sketch's origin) gives 2.37e-7 at Δ 0, 2.30e-7 at 10, 1.09e-6 at 100, −1.36e-4 at 1000, and −1.09e-2 at 10000, every one a valid solid of 6/9/5; the same disc at Δ 1000 about a construction line through its own height (so Δ = 0) gives 2.37e-7 again. The ×100 radius costs nothing of the kind: it scales with the profile, as the scale rows of section 2 show.

### The sweep (FH:373–405)

8. `LimitTolerance(path, 1e-7 · 1e-6 · size)`, `size` the path's bounding-box diagonal (of the hundredfold path).
9. `BRepOffsetAPI_MakePipe(path, face, GeomFill_IsFrenet, ForceApproxC1 = false)`, for every angle since `c7d85ff9d9` (2024-03; `MakePipeShell` with an auxiliary spine before it, `2ba95b3423` to `bf3ccbc5b6`). **There's no auxiliary spine at 1.1.3**, which the roadmap's helix row assumed.
10. The solid is reversed if a point at infinity classifies inside it.
11. `LimitTolerance(result, 1e-7 · size · Tolerance)`. OCCT's `ShapeFix_ShapeTolerance::LimitTolerance` with no maximum only raises tolerances below the floor; it lowers none.
12. `ShapeFix_Solid`, its result kept where `Perform()` reports a change (`39c902c616`, "try to auto-fix any invalid generated helix").

### The boolean (FH:409–498)

`FCBRepAlgoAPI_Fuse`, `_Cut`, or `_Common` (`Outside`), with the automatic fuzzy value (`cf8ad66373`; 10 × the diagonal × 1e-7, as every PartDesign boolean at 1.1.3, docs/ports/booleans.md). Then `getSolid`, which **keeps only the first solid**: a helix that doesn't touch its base is dropped silently at 1.1.3 (main checks the raw result first, `357babf9f0`, #23634). Refine may fail with a warning (`142f2aff39`).

## 2. Edge cases, probed

FreeCAD 1.1.3, additive, no base unless a row says so. "By hand" is Pappus for a screw motion: a profile of area A whose centroid is r̄ from the axis, swept T turns at any pitch, makes A · 2πr̄ · T while the turns don't meet. It's exact (the screw moves every point of the profile along a helix of its own radius, and the volume element is A times the centroid's horizontal travel). Counts are faces/edges/vertices.

| Case | Profile, pitch, height | FreeCAD 1.1.3 | By hand | Relative |
|---|---|---|---|---|
| H1 | Disc r 1 at 10, P 5, H 20 (4 turns) | 789.568538846, valid, 6/9/5 (2 planes, 4 B-spline faces of 6 × 12 poles, degree 6 × 11), largest tolerance 2.84e-5, centre (0.000004, 0, 10), 0.05 s | 80π² = 789.568352087 | 2.37e-7 |
| H1s | The same, angle 1e-9: one unbroken path | 789.568570487, 3/3/2: one side face | the same | 2.77e-7 |
| H2 | H1 left-handed | the same volume to its last bits | | |
| H2r | H1 reversed | H1 turned end for end (a half-turn about a line square to the axis, FH's `Reversed` rotation), running down from the profile, its hand kept | | |
| HAND | H3 (2.5 turns), right and left | centres of mass (0, 1.276422, 6.25) and (0, −1.276422, 6.25): `LeftHanded = False` turns counter-clockwise about +Z as it rises, right-handed | ȳ = 10.025 · 2/(5π) = 1.276423, r̄ for the volume (100π + π/4)/(10π) = 10.025 | |
| Δ | H1 sketched Δ up the axis from its base (`V_Axis`) | Δ 10: 2.30e-7; 100: 1.09e-6; 1000: −1.36e-4; 10000: −1.09e-2, each valid, 6/9/5 (the port review's probe and the note's); Δ 1000 about a line through the profile's height: 2.37e-7 | 80π² | |
| H3 | H1 at 2.5 turns | 493.480279116, 5/7/4 | 50π² = 493.480220054 | 1.20e-7 |
| H12 | H1 at a quarter turn | 49.348028102 | 5π² = 49.348022005 | 1.24e-7 |
| H13 | H1 at P 3, 30 turns | 5921.764041454, 32/61/31, 0.07 s | 600π² = 5921.762640654 | 2.37e-7 |
| H4 | Unit square centred at r 10, P 5, H 20 | 251.327471734, 18/36/20 | 80π = 251.327412287 | 2.37e-7 |
| H4s | The same, unbroken | 251.327481889, 6/12/8 | the same | 2.77e-7 |
| H5 | H1 at P 1.5: each turn overlaps the next | **valid**, 789.5685: the overlap counted twice | not a solid | |
| H6 | H1 at P 2: each turn touches the next | **valid**, the same volume | not a manifold solid | |
| H10 | Disc centred on the axis | "Helix: Error: Result is self intersecting", Invalid | | |
| AX_touch | Rectangle x 0 to 5, z 0 to 2 (on the axis), P 5, H 20 | 628.318878421, **invalid** (`isValid()` false), 19/38/21 | 200π = 628.318530718 | 5.5e-7 |
| AX_cross | Rectangle x −1 to 5 (across the axis), P 5, H 20 | 603.186119834, **valid**: a wrong solid | not a solid | |
| HALF | Rectangle x 9 to 11, z 0 to 4, P 2, H 1 (half a turn, pitch below its height) | 251.327847532, valid | 80π = 251.327412287 | 1.73e-6 |
| H7 | Subtractive: rectangle r 9 to 11, z 4.5 to 5.5, P 3, H 15, from a cylinder r 10, h 30 | 9126.328709562, 1 solid, 25/49/26 | 3000π − 95π = 2905π = 9126.326658678 | 2.25e-7 |
| SUB | Subtractive: rectangle r 10 to 11, z 0 to 1, P 2, H 4, from a cylinder r 11, h 8 (TestHelix's giant at e = 1) | 2909.114885887, 13/24/13 | 968π − 42π = 926π = 2909.114797224 | 3.05e-8 |
| H11 | Disc r 1 at (10, 5), P 5, H 20, fused onto a rod r 9.5, h 30 | 9151.945577095, 17/32/17, 0.28 s | 2707.5π + (160/3)π² + 22√3π = 9151.951769025 | −6.77e-7 |
| H11u | The same, unbroken | 9151.949609167, 11/23/14 | the same | −2.36e-7 |
| TH | A triangle cut into a rod r 5 as a thread, broken and unbroken | 2241.991358777 (35/68/35) and 2241.989118396 (17/41/26) | | 1e-6 apart |
| H8 | H1 at angle +10°: a cone | 928.789188306, 3/3/2 | A · π · T · (r₀ + r₁) = 928.790555674, for a rigid meridian | −1.47e-6 |
| H8n | H1 at −10° | 928.789360197, its box z −21.9 to 1.9, x up to 14.53: the +10° cone run downwards, not a cone narrowing upwards | | |
| H8r, H8nr | +10° and −10°, reversed | H8r is H8n's box and H8's volume, bit for bit; H8nr H8's box and H8n's volume | | |
| H9 | A 2 × 2 square on XY about its normal (`N_Axis`), P 20, H 10: a twisted extrusion | 40.000069276 | 40 | 1.73e-6 |

**Many turns** (disc r 0.5 at 5, P 1.5; by hand 2.5π² · T):

| Turns | Per turn (broken) | One path (unbroken) |
|---|---|---|
| 30 | 740.220505182, 2.37e-7, 32/61/31, 0.05 s | 740.219151669, −1.59e-6, 0.38 s |
| 100 | 2467.401683923, 2.37e-7, 102/201/101, 0.15 to 0.28 s | 2461.245981850, **−2.49e-3** |
| 150 | 3701.102525895, 2.37e-7, 0.21 s | |
| 200 | 4934.801842130, −7.26e-8, **21.2 s** | |
| 300 | 7402.202763737, −7.26e-8, **278.9 s** | **invalid**, volume −0.648, 2/2/2 |

**Scale** (H1's helix scaled by s; by hand 80π² s³):

| s | Per turn | One path |
|---|---|---|
| 0.01 | 0.000789554, −1.8e-5 | 0.000789553, −2.0e-5 |
| 1 | 789.568538846, 2.37e-7 | 789.568570487, 2.77e-7 |
| 1000 | −2.04e-10 | −3.58e-10 |
| 100000 | 1.59e-10 | 1.97e-10 |

What the cases show:

- **Pappus holds to the B-spline's error,** about 2.4e-7 relative for a path broken at each turn, at any number of turns, and 1e-6 to 2e-6 for half a turn under its height (HALF) and the twisted extrusion; at 0.01 scale, 2e-5, where the fixed tolerances are large against the part.
- **One unbroken path degrades with turns**: 1.6e-6 at 30, 0.25% at 100, and an invalid solid at 300. FreeCAD's rule (an edge a turn at angle 0) is the one that holds.
- **Time has a cliff:** 0.2 s up to 150 turns, then 21 s at 200 and 279 s at 300, broken at each turn. Silico's kernel gives up a request after 60 seconds (M1's worker timeout).
- **FreeCAD builds what isn't a solid:** turns that overlap (H5) or touch (H6) are valid to OCCT with the overlap counted twice, a profile across the axis is valid and wrong (AX_cross), and one on the axis is invalid (AX_touch). Only a profile centred on the axis is refused (H10).
- **A negative angle** at 1.1.3 runs the positive cone the other way (H8n against H8r), so a taper's sign isn't a narrowing.
- **Left and right** give the same volume and are mirror images: a part turn's centre of mass lies off the axis on opposite sides (HAND). `Reversed` turns the helix end for end, which keeps its hand.
- **Where the profile sits along the axis matters to FreeCAD's precision** (Δ): far from the axis's base, the start offset puts the path far away.

## 3. Determinism

**What the stress test holds.** 605 cases, kind `i % 11`, each seeded by its index (`stress.cpp:309`). Kind 9 is 55 `BRepOffsetAPI_MakePipe` sweeps of a circle along an interpolated B-spline, with the default trihedron (`CorrectedFrenet`), all of which build; kind 8 is lofts. **No case builds a helix:** none uses a `Geom_SurfaceOfRevolution` of a Bezier, 2D curves on a surface, `BRepLib::BuildCurves3d` (OCCT's `AdvApprox`, the approximation that makes the path's B-splines), the `GeomFill_IsFrenet` trihedron, `ShapeFix_ShapeTolerance::LimitTolerance`, or `ShapeFix_Solid`. So Silico's determinism is unproven for every part of a helix but the pipe's own sweep.

**Why it's a risk.** An approximation iterates until an error falls under a tolerance, so one rounding difference (a `sin` one ulp off on one platform) can change a knot count or a degree, and every byte after it. Silico's answer elsewhere holds here too: OCCT built by the deterministic recipe, single-threaded requests, and `libm` through its shim on both platforms, so every transcendental the approximation calls is the same function. What's unproven is that nothing in these paths escapes those: a parallel loop, a hash order, an uninitialised field, a timer. `ShapeFix_Solid` and `LimitTolerance` walk maps whose order is the shape's, which should be stable, but no case has exercised them.

**What was seen.** On FreeCAD's own OCCT (conda's build, not Silico's recipe), H1's B-rep text was the same, byte for byte (its digest's first bytes `8c490fb41b9a4ada`), twice in one process and in three processes, and the volumes' bits were equal across reruns. That's one machine and one platform.

**The plan** (decision 9): before any kernel code, a set of helices is appended to the stress test, seeded apart from the 605 (`helix000` to `helix059`, each from its own seed, built after the 605, so those entries stay byte for byte and their keys don't move), each built exactly as the kernel will build it (section 7.3): random radii (1 to 50), each profile at least 0.5 across the axis and along it, pitches above the profile's height, 0 to 30 turns and then five of 45 to 100, so the reference holds the cap's (decision 10) and needn't be reopened when it's reached, either hand, either direction, a whole or part last turn, discs, rectangles, and triangles, and half of them fused to or cut from a cylinder with the automatic fuzzy value. Every volume has a closed form: an unfused helix is Pappus's; a fused or cut one is a rectangle straddling a coaxial cylinder's radius c (from a to b, a < c < b, h tall along the axis), the cylinder spanning the helix's axial range with room to spare, so the part of the profile inside it, (c − a)h at r̄ = (a + c)/2, is swept by Pappus too: fused, the cylinder plus the helix less (c − a)h · π(a + c) · T; cut, the cylinder less the inside part's sweep. Each straddle keeps c − a and b − c at least a quarter of b − a, and a fused or cut case's error is held to 1e-4 of its helix's own Pappus volume, not of the result's, so a boolean that does nothing to a thin straddle can't pass inside the cylinder's share. FreeCAD 1.1.3's own straddles, fused and cut, erred by up to 2.7e-5 of their helix's volume (a 0.05 tall at radius 0.5 to 0.9, 30 turns; the round-3 tests review's probe), so the bound is 1e-4 of it, where a boolean that does nothing errs by at least a sixteenth; and the generator's sizes are probed on FreeCAD before its reference is written, the unfused helices' 1e-5 among them. That probe (Helix 1, tests/determinism/README.md) set the radii's floor at 1 and the profile's at 0.5: nearer the axis or thinner, the sweep's error, its surfaces up to about 3e-6 off their own, passes 1e-5 of a helix's volume, on FreeCAD as on Silico (1.8e-5 for a triangle 0.4 across at radius 0.7 on both). Ten runs on each checked platform must agree byte for byte. The reference is protected, so its new entries are the maintainer's to approve, and a run that moves one of the 605 is a failure.

## 4. FreeCAD's history

`git log --follow` on FH and `.h`, TS's helix builders, the task panel, and the tests, from `59ec3cb141` to main. ✓ is in 1.1.3; ✗ main only. Not behavioural, and left out: `6bcd37093c`, `ac3ce00b63`, `9f93bf3b3c`, `7dad9a908f`, `3d03f0a468`, `9b7572e9a9`, `1995d84edd`, `fa8f29aed4`, `935bdf9a0f`, `a348a1bc82`, formatting, and SPDX.

| Commit | Date | What and why | 1.1.3 | What Silico takes |
|---|---|---|---|---|
| `59ec3cb141` | 2020-12-25 | The feature: `MakePipeShell` in Frenet mode, ends from `Simulate(2)`, caps, sewing; the radius the least distance to the axis | ✓ | |
| `8efbe8861f` | 2021-02-05 | The radius and offset from the profile's bounding-box centre | ✓ | The kernel computes it as FreeCAD does (decision 8) |
| `692900d085`, `3e2780a511` | 2021-02-05 | A profile on the axis: "self intersecting" | ✓ | Stricter: any point within 1e-7 of the axis (decision 7) |
| `1d0466d6f2` | 2021-02-15 | The proposal: pitch 1.1 × the diagonal, height 3 × pitch; the old one self-intersected after an axis change | ✓ | The dialog's first values |
| `f982112e24`, `965250246a`, `8b9afbd921` | 2021-03 to 07 | Turns in [Confusion, INT_MAX], Angle in [−89, 89] | ✓ | Turns capped at 100 (decision 10) |
| `98b52b09d6` | 2021-03-06 | `height-turns-growth`; the path from `makeSpiralHelix` | ✓ | Not growth (*Not in the first cut*) |
| `169c38622c` | 2021-11-24 | The profile's normal as the axis: a twisted extrusion | ✓ | Not taken: an axis lies in the sketch (decision 5) |
| `1358cd021f`, `35683883cb`, `3cff3202ef`, `0a27540479`, `d2dc6ca7dd`, `6efd5f1bf6`, `bb3d02298d` | 2021-11 to 12 | Growth mode's checks, a negative growth, `safePitch` rewritten | ✓ | |
| `501c3dc657` | 2021-12-02 | Any axis accepted (`ForbiddenAxis::NoCheck`) | ✓ | |
| `2ba95b3423` | 2022-01-09 | PR #5363: an auxiliary spine for cones under Frenet; **the radius × 100**; the fallback radius 1000 | ✓ | The × 100, kept (decision 8) |
| `ea81ce76b4` | 2022-03-23 | #6482, negative cone angles: **the start offset × 10000** | ✓ | Not taken: the axis's base is the profile's own height, so the offset is 0 (decision 8; Δ in section 2) |
| `b2eb67e806` | 2022-10-31 | PR #7674: Frenet at angle 0, the auxiliary spine otherwise | ✓ | |
| `d472927bba`, `94ca51b779` | 2023-11 | #9377 ("Helix insufficient precision": two solids beside a gear): one `MakePipeShell`, `MakeSolid` | ✓, superseded | |
| `bf3ccbc5b6` | 2024-01-08 | PR #11598, "random failures at different numbers of turns": `MakePipe` in Frenet mode at angle 0; **TestHelix added** | ✓ | |
| `c7d85ff9d9` | 2024-03-25 | PR #12977: `MakePipe` for every angle, the path unbroken; the tests' tolerances loosened | ✓ | |
| `dcfae6a897`, `74e5c3fafb` | 2024-08-05 | #13931 (a subtractive helix that didn't work): reverted and the revert reverted the same day | ✓ | |
| `ffb2ebe4c6` | 2024-08-22 | **An edge a turn at angle 0** ("prevents an OCC issue"), unbroken otherwise ("or the solid is invalid"); TNP's counts (6, 12, 8) → (14, 28, 16) | ✓ | An edge a turn (decision 3) |
| `355610cfb3` | 2024-09-03 | The start offset's rule, "alternative to the legacy use of an auxiliary path"; it measures the offset from the profile's height, not the world origin, so at angle 0 it's 10000 · Δ | ✓ | The cause of Δ's lost digits |
| `cf8ad66373` | 2024-10-21 | PR #17119: booleans with the automatic fuzzy value; the FuzzyBoolean test with `helix1.brep` | ✓ | Silico's booleans already (booleans.md) |
| `7680872e41` | 2024-11-11 | PR #17356, fixing #17113 (endless recursion around a cylinder), #9377, #11083: `Tolerance`, both `LimitTolerance` calls, `BuildCurves3d`'s tolerance scaled; the three giant tests | ✓ | Kept, `Tolerance` fixed at 0.1 (decision 8) |
| `c4528eb3a5` | 2024-12-03 | A negative angle's start offset; testNegativeCone | ✓ | Not taper (*Not in the first cut*) |
| `39c902c616` | 2025-07-25 | `ShapeFix_Solid` on the swept solid | ✓ | Kept, and the result checked valid after it (decision 8) |
| `357babf9f0` | 2026-05-04 | #23634: "Result has multiple solids" checked on the raw result, before `getSolid` drops all but the first | ✗ | S5: more than one solid refused |
| `4a71de647d`, `9d842f08a6`, `6293a0d873` | 2026-07 to 09 | An `Operation` enum for `Outside`; the boolean with history; its restore fixed | ✗ | Two types, no common (decision 2) |

The task panel: `e92fbceb7e` (OCCT's map error worded "helix touches itself"), `3cef5da1ad` (no division by a zero pitch), `ffe240a539` (the status refreshed after each recompute).

FreeCAD's issues on the helix: #9377, #17113, and #11083 (precision and tolerance, against booleans with exact cylinders), #13931 (subtractive), #6482 (negative cones), #17394 (an integer overflow in the giant tests on Windows), and #23634 (the multiple-solids message). PR #11598's "random failures at different numbers of turns" is the only note of anything like nondeterminism; no issue reports a run-to-run difference.

## 5. FreeCAD's tests

At 1.1.3. The sketch on `XZ_Plane` maps sketch x to X and y to Z, so `V_Axis` is the model's Z; on the default `XY_Plane`, `V_Axis` is Y. "Port" means a Silico test from the same setup, its value by hand.

| Test | Setup and assertions | Port |
|---|---|---|
| TH `testHelicalTubeCase` (41–70) | Circles r 7.5 and r 10 about (−40, 0) on XY, `V_Axis`, P 35, H 100 (2.857 turns): one solid | Its volume by hand, the annulus 43.75π at r̄ 40 over 20/7 turns: 10000π² = 98696.044011 |
| TH `testCircleQ1` (72–104) | A circle r 1 at (2, 0), P 3, mode 1 (pitch and turns), T 2: 78.957; then angle 25°: 134.17; then an annulus: 100.63 | The first, 8π² = 78.956835; the tapered two wait for taper |
| TH `testRectangle` (106–139) | A rectangle (0, 0) to (5, 5) on XY, P 50, H 150: YMin 0, volume 375π = 1178.097245 | Refused: the rectangle lies on the axis (decision 7, AX_touch); ported moved off it, (1, 0) to (6, 5): 25 · 2π · 3.5 · 3 = 525π |
| TH `testGiantHelix` (141–197) | A square e × e at (10e, 0) on XZ, P 2e, H 4e, for e = 10^k: valid, ZMin 0, volume 42π e³ | For k = −1 to 4, the kilometre's reach the limit (e = 10⁵ puts the square at 10⁶) |
| TH `testGiantHelixAdditive` (199–263), `testGiantHelixSubtractive` (265–329) | The same on a cylinder r 10e (additive) or r 11e (subtractive), h 8e, T 2.5 ("full turns truncate the cylinder due to seam alignment"): the cylinder plus or minus the helix | Both, k = −1 to 4, by hand |
| TH `testCone` (331–381), `testNegativeCone` (383–425) | Tapered, ±30° | Wait for taper |
| TNP `testPartDesignElementMapHelix` (789–822) | A unit square about its normal (`N_Axis`): counts (14, 28, 16), map size at least 26, volume = area × height | Not ported: no twisted extrusion (decision 5). Its counts confirm an edge a turn: 4 sides × 3 turns + 2 caps |
| TNP `testPartDesignElementMapSubHelix` (976–999) | A 10 mm box, a unit square at (5, 5) on XY, `V_Axis`, reversed, the defaults: map size 50, (10, 24, 16), volume 991.3606 | As an oracle case: the volume isn't by hand (the helix leaves the box) |
| `tests/src/Mod/Part/App/FuzzyBoolean.cpp` (48–140) | `helix1.brep` fused with `cylinder1.brep`: faulty without a fuzzy value, clean with 1 or 10 | Not ported: a fixture, not a document; Silico's booleans are fuzzy already |

## 6. SolidWorks and Fusion

Written into docs/ux (solidworks.md §5, *Helix and spiral, and swept threads*; fusion.md, *Coil*). In short:

- **SolidWorks** makes the helix a curve from a sketched circle ("The diameter of the circle controls the starting diameter"), *Defined By* Pitch and Revolution, Height and Revolution, or Height and Pitch (or Spiral), clockwise or counter-clockwise, *Reverse direction*, a start angle, and a taper; the solid is a swept boss or cut along it. Its sweep refuses self-intersection ("Neither the section, the path, nor the resulting solid can be self-intersecting"), and its Thread Guidelines say "The height of the pitch must be greater than the profile between the revolutions".
- **Fusion's Coil** is a primitive: a plane, a centre, a diameter, *Type* Revolution And Height, Revolution And Pitch, Height And Pitch, or Spiral, *Rotation*, *Angle* (a taper), a *Section* chosen from four shapes, and an *Operation* (Join, Cut, Intersect, New Body). Threads are a tool of their own, cosmetic or modelled.
- **FreeCAD** is a sketch-based feature: any profile, an axis, and its modes. Silico follows it there, with SolidWorks' behaviour on the pitch.

## 7. What Silico does

### 7.1 The document

**As built:** `pitch_height` in Helix 3 (#674); `pitch_turns` and `height_turns` after it, their turns the planes' `Proportion` (#663), with the checks only their nine decimals can fail (*What Helix 3 found*) and section 7.8's three forms giving the same bytes. The third value is derived as an exact ratio of the integers (`HelixExtent::turns`, `NmRatio`): `pitch_turns`' height P · T / 10⁹ nm, `height_turns`' pitch H · 10⁹ / T nm. The kernel is sent the derived length as `Length::mm` gives a whole number of nanometres, so a length given and the same length derived are the same bits, and otherwise its whole nanometres and the rest, each converted once.

**Two types,** `helix`, which fuses its sweep with its `base` if it has one, and `helix_cut`, which cuts it from its `base`, as pad and pocket, revolve and groove are (decision 2). After `id`, `type`, `v`, `name`, and `suppressed` where it's true, each writes these, each required and always written (D6) but `helix`'s `base`, which is left out when it has none, then `note` and `fingerprint`:

| Field | What it holds | Rule |
|---|---|---|
| `base` | A feature's ID | `helix_cut`: required. `helix`: optional, as a pad's. M2's base rules, consumed |
| `sketch` | A sketch feature's ID | Before this feature, used and not consumed (S2). Its profile is one region (section 7.2) |
| `axis` | `x_axis`, `y_axis`, or a line of the sketch by its ID | As a revolve's (S6): the sketch's x or y, or a line, construction or not, from its `from` to its `to` |
| `extent` | `{"type": "pitch_height", "pitch": P, "height": H, "reversed": false}`, `{"type": "pitch_turns", "pitch": P, "turns": T, "reversed": false}`, or `{"type": "height_turns", "height": H, "turns": T, "reversed": false}` | SolidWorks' *Defined By* and Fusion's *Type*, FreeCAD's three angle modes at angle 0. P and H above 0 and at most a kilometre; T a proportion (docs/ports/construction-planes.md, decision 6) above 0 and at most 100 (decision 10). The given two are stored and the third derived, so an edit to one keeps the other given one. `reversed`: the helix advances against the axis's direction, or along it when `false` |
| `hand` | `"right"` or `"left"` | A right-handed helix turns counter-clockwise about its direction of advance, as seen with that direction toward the eye: the right-hand rule, a right-hand thread's. `reversed` keeps the hand: turned end for end, a right-hand thread is still one |

- **`extent` follows a pad's,** a tagged object with `reversed` in it, so an agent who knows a pad knows a helix. Its type names say which two values it holds, FreeCAD's mode names without the angle.
- **No angle, growth, start angle, or tolerance** in the file (decisions 5 and 8).
- **Canonical form** (D7): the feature holds an object, so its members are written one to a line.

A spring, the plan's disc r 1 at 10 from the axis, four turns at pitch 5:

```json
{
  "id": "x0000001",
  "type": "helix",
  "v": 1,
  "name": "Spring",
  "sketch": "s0000001",
  "axis": "y_axis",
  "extent": {"type": "pitch_turns", "pitch": 5, "turns": 4, "reversed": false},
  "hand": "right"
}
```

A thread cut into a rod, 30 long at pitch 1.5:

```json
{
  "id": "x0000002",
  "type": "helix_cut",
  "v": 1,
  "name": "M10 thread",
  "base": "p0000001",
  "sketch": "s0000002",
  "axis": "na000001",
  "extent": {"type": "pitch_height", "pitch": 1.5, "height": 30, "reversed": false},
  "hand": "right"
}
```

**The turns, exactly.** The core works the number of whole turns n and the last part f (0 ≤ f < 1) out of the document's integers, never from a division in floating point: `pitch_height` from the nanometres, n = H div P and f = (H mod P)/P; the turn forms from the proportion's nine decimals, n its whole part and f the rest. So 30 at pitch 1.5 is 20 whole turns and no part, wherever FreeCAD's `H/P`, in floating point, lands. FreeCAD builds n + 1 edges where f > 1e-7 and n otherwise (TS:2466–2493): the kernel is sent n and f, and an edge for each.

### 7.2 The profile and the axis

The profile is the sketch's (M3.5), and the axis placed by the sketch's frame as a revolve's (`SketchPlane::place`). Checked in the core from the solved coordinates, before any kernel step, each refusal naming the feature:

- **One region** (`regions`): the sweep's rule (S5), which FreeCAD's helix holds too (`TopoDS::Face` of the profile), and SolidWorks' Thread Guidelines ("more than one closed contour"). Holes in it are fine (`testHelicalTubeCase`).
- **Off the axis** (`axis`): every point of the region more than 1e-7 from the axis's line, by S6's closed forms (a line's ends, an arc's extreme points, a circle's centre ± its radius). Stricter than a revolve's, which may touch: a helix touching the axis builds invalid (AX_touch), and one across it builds a wrong solid OCCT calls valid (AX_cross) (decision 7).
- **An axis of no length** (`axis`), S6's rule.
- **Turns that meet** (`extent.pitch`; section 7.4's table gives each form's parameter, a turn short of whole `pitch_height`'s `extent.height` and the turn forms' `extent.turns`): with n ≥ 1, the pitch at most the region's extent along the axis plus 1e-7 is refused. After a whole turn the profile is back in its half-plane, moved one pitch along the axis, so a region as tall as the pitch touches its next turn and a taller one overlaps it, which FreeCAD builds as a valid solid of the wrong volume (H5, H6). The extent is the outer loop's span along the axis, closed-form as above. It's SolidWorks' Thread Guidelines' rule, conservative for a profile that could nest into its next turn (decision 6). With n = 0 no point is swept twice, but the end face, the start face turned 2π(1 − f) back about the axis and raised H, can lie within OCCT's tolerance of the start, and so can the body's side just before the end, where its bottom passes the start's top. The least bound of the gap between the start face and the body turned φ back from it, for φ from the end's 2π(1 − f) to half a turn (a turn of at most a half has none: all of it is joined to the start through the body), the chord 2 r_min sin(φ/2) at the profile's nearest point to the axis combined with how far the body's bottom is above the profile's top (P(1 − φ/2π) less the extent along the axis, where that's positive), at most 1e-7, is refused as turns that meet, whatever the pitch (`short_turns_gap`) (Helix 3's /break-it: the farthest point's travel over 1 − f, first given here, measures the end against the start moved a pitch, and misses a profile taller than its height, whose start is beside its end). Its suggestion is a smaller height, or the profile farther from the axis, either of which only widens the gap. Past 1e-7 and within the built solid's own tolerance (2.8e-5 to 1.3e-4 in the port review's probes), OCCT builds such a helix, and one of whole turns whose pitch is that near the profile's extent, as a solid `BRepCheck` calls valid and only a boolean check finds touching itself, as FreeCAD builds it; some build invalid, which the result check refuses (round 3 of Helix 3's review, below). Otherwise the pitch is free (HALF).
- **A helix that moves nothing** (`extent`): the farthest point's travel, √((2π r_max T)² + (P T)²), at most 1e-7, as a revolve's angle that moves nothing.
- **A sliver of a last turn** (`extent`): the farthest point's travel over f at most 1e-7 mm. A part under 1e-5 of a turn is the gate's (section 7.4), in integers. FreeCAD drops a part of 1e-7 of a turn or less (TS:2486, `Precision::Confusion()`; at exactly 1e-7 its floating-point fraction can fall either side, T 4.0000001 giving 1.0000000117e-7 and a seventh face), building 6/9/5 for T 4.00000005 as for 4 (the port review's probe), and builds a part between 1e-7 and 1e-5, which OCCT builds wrong (section 7.3, *Slivers*): Silico refuses every part under 1e-5 of a turn, naming the whole number, so what's built is what the file says, and the oracle never compares an edge one side has and the other hasn't. A departure from FreeCAD's guard, by a factor of a hundred.
- **Steepness** (`extent.pitch`): a pitch more than 100 times the profile's radius, the distance from the axis, in the sketch's plane, of the centre of its bounding box square to the model's axes, taken back into the plane (the path's radius over 100, as the kernel's build takes it, and FreeCAD's `getProfileCenterPoint`), is refused. OCCT's pipe crashes or hangs on a helix far steeper (section 7.3, *Steepness*), and the kernel refuses past 150 times before OCCT sees it, the margin between the two leaving room for the core's centre, worked out from the solved sketch, and the kernel's, from OCCT's box, to differ in their last bits; the crash is never the refusal. 100 times refuses some rifling (a groove 2.85 mm out at a twist of 1 in 16", 406 mm a turn, is 142 times): a known limit, safe to loosen once few turns at those steepnesses are measured.
- **Edges and side faces** (`sketch`, `extent`): a profile of more than 500 edges (`sketch`), or more than 2000 side faces, its edges times its turns (n, plus one for f > 0) (`extent`), counted in integers: the kernel's own caps, the same constants (`MAX_HELIX_PROFILE_EDGES`, `MAX_HELIX_SIDES`), which need no margin between core and kernel, being integers (section 7.3, *Side faces*). A thread's or a spring's profile has a few dozen edges at most; the caps can be loosened later, never tightened.
- **Reach** (`extent`): as far as the profile can reach from the sketch's origin as it turns, the axis's foot's distance from the origin (the axis's point nearest it) plus the profile's farthest point's from the foot, plus the height, past a kilometre. Turning about the axis moves no point farther from the foot, so an axis through the origin gives the profile's farthest point from the origin.

**What Helix 3 found.** Two of these can't fail for `pitch_height`, and are built with the turn forms (a disc r 0.0001 at 0.0005 from the axis at a pitch of a nanometre moves 3.8e-8 in 0.00001 of a turn): a helix that moves nothing, and a last part turn that moves its farthest point no more than 1e-7. Each one's travel along the axis alone is a whole number of nanometres (the height, and the height's rest H mod P), at least 1 nm, ten times 1e-7 mm; the turn forms' nine decimals can say less. Its /break-it found three more:

- **A turn short of whole can meet its start where the farthest point's travel says it can't.** The travel over 1 − f measures the end against the start moved a pitch; a profile taller than its height has its start beside its end, turned 2π(1 − f) back. A strip 151 tall at 1.75 to 2.25, at pitch 150 and height 149.999999, built a solid whose end lay 9.4e-8 from its start, which `BRepCheck` called valid. So with n = 0 the rule became the end face's gap's least bound, at most 1e-7; round 2 of the review found that too little, and the rule is now section 7.2's, over the body's side as well:

  A strip from 0.01 to 2, 99.9999 tall, at pitch 100 and height 99.99999, ends 9e-5 above the start's top, but a millionth of a turn back from the start its body's bottom passes the start's top 6.3e-8 from it; FreeCAD 1.1.3 builds it valid, its boolean check finding it self-intersecting. So the bound is taken over the body's side from the end to half a turn, its chord bounded below by its slope (the chord is concave), the least distance of a segment from the origin. It's conservative where the profile's nearest point isn't where its end and start overlap.

  The margin stays 1e-7, which round 3 found leaves a silent band. The port review's probes on FreeCAD 1.1.3 (each with a boolean check) built every helix whose gap was under the solid's own tolerance (2.8e-5 to 1.3e-4) as valid and self-intersecting, or invalid, short of a whole turn and of whole turns alike, and every one above it clean. Valid and self-intersecting: a strip from 0.01 to 2, 99.9998 tall, at height 99.99999, 1.3e-7 apart; a strip from 1.75 to 2.25 at height 149.9999, 7.3e-6; a disc 2 tall at pitch 2.000001; a pitch 1e-4 over the profile's extent at pitch 1 (at pitch 10, clean). Invalid, which the result check refuses: a strip from 1 to 2, 99.99999 tall, at height 99.999999, 6.3e-7 apart; a pitch 2e-7 to 1e-5 over the extent at pitch 10, and 1e-6 at pitch 1. The kernel's tolerance floor (1e-7 · the path's diagonal · 0.1) is far under those tolerances, so no margin known before the build predicts them. FreeCAD builds the same solids without a word. **Decided (Fable, 2026-12-12):** the margin stays 1e-7, following FreeCAD, and the band is documented: a margin on the axial gap would leave a band of its own on steep helices, where the boolean check's 3D distance is far smaller, and the built solid's tolerance, which varied about fourfold across the probes, isn't known before the build. Its precedents are a revolve just short of a whole turn (M1's slit cases, 360° less 6e-6) and booleans just past the fuzzy value. So no case inside the band (section 7.8's P 2.0000002 among them) goes in Helix 4's protected oracle, where a later tightening would refuse files that build today.
- **The steepness's radius is the kernel's:** the centre of the profile's box square to the model's axes (OCCT's, and FreeCAD's `getProfileCenterPoint`), taken back into the sketch's plane, not its box in the sketch's axes. On a tilted face they differ by more than the margin between 100 and 150 (a triangle on a face square to (1, 1, 1): 1.40 against 4), and the kernel refused, in its own words, a helix the core sent.
- **The reach is from the axis's foot,** as above: a disc at the origin turned about a line 600 m off it reaches 1.2 km, which the kernel failed to build, as `kernel_failed`.

The steepness's radius, the kernel's and FreeCAD's box centre, depends on how the sketch's plane is tilted against the model's axes: on a tilted face a profile's box centre can fall far nearer its axis than the profile does (a triangle (1, 1), (50, 30), (100, 1) about the x axis of a face square to (1, 1, 1): 1.066 against 15.5 in the sketch's own axes), so a pitch the same sketch takes on `xz` is refused there. It follows the kernel, which refuses past 150 times that radius before OCCT sees it; a later kernel change could take the in-plane box centre instead, which moves no point of the solid but would change the protected stress bytes.

And a message's lengths are written as a document holds them, to the nanometre, the steepest pitch suggested rounded down to one.

**Every value a suggestion names is one the gate takes** (the turn forms' /break-it). Rounding a bound to a billionth or a nanometre can land on a sliver, or a value past another limit: P 99999.995 at T 10.1 rises past a kilometre, and the most turns within it, 10.0000005, leave a part of 5e-7 of a turn, so 10 is suggested; H 1 in a billionth of a turn is a pitch past a kilometre, and the fewest turns within it, 0.000001, are a sliver, so 0.00001; a sliver's "or at least" whole + 0.00001 is left out where that rises past a kilometre (P 19999.999999 at T 50.000000001 is told 50 alone); a larger pitch or fewer turns for turns that meet is offered only where the pitch it gives is past the profile's extent as the message gives it, to the nanometre, as well as past the extent and 1e-7, and one the steepness check takes too, at most 100 times the profile's radius, and at most a kilometre (a strip 1000002 tall is told only to shorten the profile, as is one 300 tall 1.5 from its axis); and `pitch_height`'s larger pitch only where one of those leaves no sliver of a part turn at its height, which stays (`takeable_pitch`) (a strip 300 tall 10.5 from its axis at P 0.001 and H 0.003 is told only to shorten the profile, and at H 0.003001 the pitch too); the steepness's fewest turns round up past a sliver (H 2000.000001 at radius 10 is told 2.00001, not 2.000000001), and where they'd be over 100 only moving the profile is offered; and `pitch_height`'s steepest pitch that leaves a sliver is replaced by the largest in its band of whole turns that doesn't, H / (n + 1e-5) rounded down (H 2000.000001 is told 999.995, where 1000 leaves a nanometre), or, where every pitch that steep is over 100 turns, the height at most 100 of it with that pitch. `pitch_turns`' height under a nanometre (a nanometre's pitch in under a turn) isn't refused by the gate, as `height_turns`' pitch under one is: the document holds no height, and such a part turn builds where its profile turns far enough (half a turn at a nanometre's pitch is all but a half revolve); where it moves no more than 1e-7, the rebuild's check that a helix moves something refuses it, which a gate refusal would leave unreachable. FreeCAD 1.1.3 builds such helices valid (`Mode` 1 at P 0.000001 and T 0.5, 0.00001, and 0.05, heights 5e-7 to 1e-11 mm: 10π² and Pappus within 5e-7, the port review's probe of #675), so Silico follows it, and neither snaps the turns nor rounds the derived height to a nanometre (the exactness rule). A suggestion's "at least" or "at most" bounds the value; values past the one named can still be slivers.

### 7.3 The kernel

**One new request, `HelixSweep`** (decision 8), as dumb as `Copies`: it takes the profile's faces (the faces step's result, one face), the axis as a point and a unit direction in 3D, the pitch, n and f, the hand, and `reversed`, and builds FreeCAD 1.1.3's angle-0 helix (section 1, steps 1 to 12) with one change: the profile's bounding-box centre; **the axis's point moved along the axis to the centre's own height**, so the start offset (step 4) is 0 (FreeCAD's base is wherever the sketch's axis starts, and its path goes 10000 times as far out, losing digits: Δ in section 2); the path a hundred times its radius out on a `Geom_SurfaceOfRevolution` of a straight Bezier meridian, an edge a turn and one for f where f > 0, `BuildCurves3d` at 1e-13 · (r_b + r_t), `LimitTolerance` on the path, `MakePipe` with `GeomFill_IsFrenet`, the inside-out check, `LimitTolerance` on the solid with FreeCAD's `Tolerance` of 0.1, and `ShapeFix_Solid`. Moving the axis's point along the axis changes no point of the solid in exact arithmetic (the screw motion is the same about any point of its axis), so it's the same solid, built with FreeCAD's precision at Δ 0 wherever the profile sits. It runs single-threaded.

**The axis's length, a second departure** (found in Helix 4's port review, probed on FreeCAD 1.1.3). FreeCAD's axis direction is its sketch line's end less its start, never normalized: `SketchObject::getAxis` (SketchObject.cpp:1707) returns `Base::Axis(start, end - start)`, and `Helix::updateAxis` stores it as it is. So in `generateHelixPath`, for a construction line L mm long, the path's radius is 100 · L · r and the start offset 10000 · L · Δ, and the tolerance floor (1e-7 · 0.1 · the path's diagonal) grows with L. Silico's direction is a unit one: it builds FreeCAD's L = 1 helix whatever the line's length, as a solid shouldn't depend on how long a line was drawn. That is also FreeCAD's own build about a sketch's axes: `Part2DObject::getAxis` (Part2DObject.cpp:90–101) gives `H_Axis`, `V_Axis`, and `N_Axis` unit directions, and TestHelix's cases turn about `V_Axis`.

FreeCAD's H1 about a construction line 1, 10, 100, and 1000 long:

| L | Volume | Largest tolerance |
|---|---|---|
| 1 | 789.568538846 | 2.842e-5 |
| 10 | 789.568538718 | 2.842e-4 |
| 100 | 789.568538205 | 2.842e-3 |
| 1000 | 789.568521490 | 2.842e-2 |

Each is valid, 6/9/5, and passes the boolean check. With every oracle case's axis line moved to 10, 100, and 1000 long, 18 of the 21 still agree within `Tolerance::HELIX`. The other three fail FreeCAD's own boolean check (`BOPAlgo GeomAbs_C0`) at every one of those lengths, where Silico builds them valid: `testHelicalTubeCase`'s annulus, and the giant tests at e = 10 and 100. The oracle's cases use a line 1 long, where the two builds are the same. `adversarial_helix_oracle.rs` pins both outcomes at L = 10: the spring agrees, and the tube fails FreeCAD's check. **Decided (Fable, 2026-12-12):** the unit direction stays. FreeCAD's dependence on the length comes from its own unnormalized `getAxis`, not from OCCT, its sketch axes are already unit, and at L ≥ 10 three cases fail its own boolean check. No protected case at L ≠ 1, as one that agrees would pass under either build. Silico's spring about a line 1 long, one 10 long, and the sketch's y axis is one solid, byte for byte, with one fingerprint (`helix_documents.rs`). The issue is drafted for FreeCAD upstream.

**It returns** the solid and its history, from the pipe's own maps (`BRepFill_Pipe::Face(spine edge, profile edge)`, and its first and last shapes), each vertex's side found from its edges' side faces (section 7.3, *A profile with a hole*), carried through `ShapeFix_Solid`'s reshape where that changes anything (its `Apply`, which gives the element the fixed solid holds: its `Value` gives a replaced edge's own record, an edge not in the result, as a half disc swept half a turn showed; an element the fixed solid doesn't hold is the helix's failure); and its refusals as data: OCCT's failure, an empty result, a result that isn't one valid solid (checked after `ShapeFix_Solid`, as every result is). FreeCAD keeps a fixed solid unchecked.

**The boolean** with the base is a step of its own, a fuse for `helix` and a cut for `helix_cut`, as a sketch feature's is (N9), with the automatic fuzzy value; then S5's one solid and S7's change of nothing.

**The fake kernel** gets a symbolic helix, its bytes saying what made it, as its other requests'.

**A hang kept.** A helix step whose worker hangs is kept for the session, as a pattern's copies step and a shell's are, with the same advice (`check` with `fresh`). The caps keep a helix well inside the worker's 60 seconds: the turns (decision 10), the profile's edges, and the side faces (*Side faces*, below).

**What Helix 2 found** (the kernel's request, `Op::HelixSweep`, measured on the CI VM, 2026-12-12; FreeCAD 1.1.3's build is the same, so it shares each):

- **The history, by turn.** OCCT's `Generated` list names no turn, so the bridge reads the pipe by path edge (`BRepOffsetAPI_MakePipe::Generated(spine edge, profile edge)`, `BRepFill_Pipe`'s face for each pair). It reports facts only (#707): the face's first and last faces and its solid, each profile edge's side face in each turn, and each profile vertex's start, the first face's vertex nearest its point (`BRepFill_Pipe::Edge` finds no vertex of a profile's hole), each through `ShapeFix_Solid`'s reshape. The core pairs the rest from the result's topology (`History::paired_helix`): an edge's start and where each turn ends as the one edge its sides there share (with the first face, the next turn's side, or the last face), and a vertex's side in each turn as the one edge from where the turn before ended that lies on a face of this turn and none of the turn before, and where the turn ends as that side's other vertex; the worker pairs it too, to refuse a result that isn't a helix turn by turn as OCCT's failure. Each profile element's start is `modified` at position 1; its side in turn t, and (an edge's or a vertex's) its counterpart where turn t ends, `generated` at position t; the face's end at the last turn's, and the solid at 1 (`History::helix_fault`). On the spring, the square, and 30 turns of the square, every face, edge, and vertex of the result is reported exactly once.
- **The cliff, and the cap.** Time grows with the turns to 150 (0.17 s for the spring, 0.49 s for the unit square), then falls off a cliff: 3.5 s at 175 turns, 200 failing or taking 11.6 s. Its cause is the path: FreeCAD's 2D segments run on in u turn after turn, so turn T's are evaluated at an angle near 2πT, where the angle's rounding, ε·2πT, on the path's radius R, reaches `BuildCurves3d`'s tolerance of 1e-13 · 2R at T ≈ 143, whatever the radius or pitch (R cancels). Through 150 turns the time stays as it was; from about 160 the approximation splits each edge toward its 10000 segments: the path's knot spans are 320 at 160 turns, 5765 at 165, and 30218 at 175. The kernel takes at most 150 (`MAX_HELIX_TURNS`); the gate's cap of 100 stays below it (decision 10). Past about 160 would mean starting each turn's segment at u 0, a departure from FreeCAD's path, which must not move the turns already allowed.
- **Steepness.** OCCT's pipe crashes or hangs on a helix that rises far faster than it turns: a profile 1 from the axis swept 100 turns at a pitch of 628 crashed, at 1000 hung past two minutes, and at 1e5 crashed in 3 turns, where every case at 300 times the distance built, to 150 turns. The kernel refuses a pitch more than 150 times the helix's radius, the profile's centre's distance from the axis (`MAX_HELIX_STEEPNESS`), as a value it can't take, before OCCT sees it; the document's limit is 100 times (section 7.2).
- **Slivers.** On the spring, a last part turn of 1e-6 or 5e-7 builds invalid (refused as an invalid result); one of 1e-7 builds a valid solid 2.5e-6 of its volume too large, as if its part were 1e-5, which no check of validity catches; 3e-6 and 1e-5 build right. The floor is a fraction of a turn, not a length: a disc r 1 at 50, pitch 20, and one r 5 at 200, pitch 40 (the same proportions at four times the size), give the same relative errors to three digits, 2.5e-6 at 1e-7 and 2.2e-8 from 5e-7 up. Where OCCT goes wrong below 1e-5 depends on the proportions (a disc r 0.25 at 2, pitch 1, builds 1e-6 2.5e-5 too large and 3e-6 invalid), and 1e-5 built right in all four. So the kernel refuses a part under 1e-5 of a turn (`MIN_HELIX_PART`), not FreeCAD's 1e-7, and the gate does too (section 7.4). A part turn's volume isn't Pappus's to 1e-5 everywhere above that floor: a half disc r 1 at 10, pitch 5, swept a quarter turn errs by 1.14e-5 (−7.2e-6 at half a turn, 2.4e-7 at one), either hand, either way, on Silico and on FreeCAD 1.1.3's PartDesign Helix alike, to 1e-14; a disc there errs by 1.2e-7. A helix of the floor alone, no whole turn before it, is valid but errs more: the half disc swept 1e-5 of a turn by 7.5e-5 (5.6e-5 at 2e-5, 7.3e-7 at 1e-4, 2.4e-7 at 1.00001), on FreeCAD alike (the round-3 robustness review's probe, a disc 6.1e-5, and the implementer's on FreeCAD); OCCT's, followed, as the floor was set for the last part of whole turns. **Accepted (Fable's ruling, 2026-12-19, the M6 milestone review's HX-2):** an error of about 6 to 7.5e-5 of Pappus's at the floor alone is OCCT's approximation of a thin sliver, FreeCAD 1.1.3's the same, and the floor stays 1e-5. `the_least_part_turn_alone_errs_from_pappus_by_under_1e_4` (helix.rs) holds the half disc swept 1e-5 of a turn within 1e-4 of Pappus's, (10π² + 4π/3) · 1e-5 = 1.0288483421567998e-3 by hand; it measures 1.0289256174365958e-3, 7.51e-5 over.
- **Tiny profiles.** A profile 1e-5 across builds invalid, and is refused as an invalid result; OCCT's own failures (a sliver turn's face it can't hand back, `TopoDS::Face`'s type mismatch) are refused as its failure. None crashes the worker. A profile centred 1.5e-7 off the axis, just past the guard, now ends at the validity check, refused as an invalid result: until #707 the bridge's own reading of the sides' adjacency threw first, refusing it as OCCT's failure.
- **Steepness is measured as the build measures it.** The path's radius is the profile's box centre's distance from the axis along the direction the helix starts in, axis × normal, in the profile's plane; on a face frame tilted off the model's axes the box centre lies off the plane, and its distance in 3D let a helix 804 times as steep as its in-plane distance through, which overflowed the worker's stack (/break-it). The helix's radius is that in-plane distance. An axis whose point lies off the profile's plane is refused too (its direction alone was checked): the core never sends one, as a document can't say one, so that refusal reaching a user is the core's bug, and isn't mirrored in the core.
- **Side faces.** The worker's time grows faster than the side faces, and with the square of the profile's edges, so no fixed time a side face holds: 4000 side faces took it 12 s as a 40-gon swept 100 turns, 13.6 s as a 250-gon swept 16, 15 s as a 500-gon swept 8, and 17 s as a 1000-gon swept 4; a 100-gon swept 150 turns (15000) took 58.7 s, and a 200-gon swept 100 turns ran past its minute. OCCT's pipe alone took 1.6 s for one turn of a 1000-gon and 24 s for a 3800-gon, and segfaults on one turn of a 4000-gon (in `BRepFill_Pipe::MakeShape`, under `BRepOffsetAPI_MakePipe`; not the stack, as it does so with the stack unlimited too), taking the worker down. The kernel refuses a profile of more than 500 edges (`MAX_HELIX_PROFILE_EDGES`) and more than 2000 side faces, edges times turns (`MAX_HELIX_SIDES`), in integers, before OCCT. At 4000 side faces the slowest within both caps, a 500-gon swept 8 turns, took the worker 15 s on the CI VM but 31.5 s in the gate on GitHub's hosted runners (2026-12-12), past the 30 s allowed there, so the cap is 2000 (Fable's ruling), its slowest a 500-gon swept 4 turns, and the gate times it on each runner (`the_most_profile_edges_build_at_the_most_side_faces_within_the_workers_minute`). That's acceptable for a rebuild in the background, cancellable and cached.
- **A profile with a hole.** `BRepFill_Pipe::Edge(spine edge, vertex)` finds no vertex of a profile's second wire: its `FindVertex` numbers a hole's vertices across both wires but looks each up in the hole's own list, and throws. So the worker never asks the pipe for a vertex's side: it reports each vertex's start, the first face's vertex nearest its point (a tie refused, so no tolerance decides it far out), and the core walks its side through each turn from the result's topology (`History::paired_helix`, by the rule in the first bullet of this section), which needs no case for a loop of two edges (a half disc's arc and line, or a D-shaped hole), whose side faces share two edges a turn. Before #707 the bridge found each side from the faces (the edge its two edges' side faces share there, or a closed edge's side face's seam, and of two, the one that starts where the vertex's side ended). The annulus, the half disc, and a square with a half-disc hole build, and their histories hold, at whole turns and short of them (each of them, and a disc of two arcs, half a turn right, a quarter turn left reversed, and two and a half turns left).
- **A history off the rule is the helix's fault, not the worker's.** A result whose elements aren't a helix's turn by turn, or one 990 m out (where `ShapeFix_Solid`'s reshape drops elements of the pipe), is refused as OCCT's failure, its cause the rule broken or the element the fixed solid doesn't hold (a warning in the log), rather than sending a history the core would call broken or advising a change to the input that wouldn't help. A profile across the axis builds FreeCAD's wrong solid, valid, its history whole (AX_cross: Pappus's volume with the part across the axis negative); the kernel leaves it to the core, which refuses it first (section 7.2).

### 7.4 Refusals

No error code is added.

**The gate,** `invalid_input`, naming the feature and the field:

| Refusal | Parameter | Source |
|---|---|---|
| `helix_cut` without a `base`; a base that breaks M2's rules | `base` | S1 |
| `sketch` not a sketch before this feature | `sketch` | S1 |
| `axis` not `x_axis`, `y_axis`, or a line of the sketch | `axis` | S6 |
| An `extent.type` not one of the three, or its fields not its own | `extent` | D6 |
| A pitch or height of 0 or less, or past a kilometre | `extent.pitch`, `extent.height` | FreeCAD's "pitch too small!", "height too small!" |
| Turns of 0 or less, over 100, or with more than nine decimals | `extent.turns` | FreeCAD's "turns too small!"; decision 10 |
| `pitch_height` whose H/P is over 100 turns | `extent.height` | decision 10 |
| A derived length a document couldn't hold: `pitch_turns`' P · T past a kilometre; `height_turns`' H / T past a kilometre or under a nanometre, each as exact ratios of the integers | `extent.turns` | section 7.1 |
| A last part turn under 1e-5 of a turn: on `extent.turns`, its nine decimals 1 to 9999 past the whole number; on `extent.height`, 0 < (H mod P) · 100000 < P, in integers, the value never snapped | `extent.turns`, `extent.height` | section 7.3, *Slivers* |
| `hand` not `right` or `left` | `hand` | |

**The rebuild,** naming the feature; what uses a refused helix is blocked on it (M2.4):

| Refusal | Code | Parameter | Source |
|---|---|---|---|
| Several regions; a point of the profile within 1e-7 of the axis; an axis of no length | `invalid_input` | `sketch`, `axis` | section 7.2 |
| Turns that meet | `invalid_input` | `extent.pitch`; `extent.turns` where the turns are what a form can change (`height_turns`', and every turn form's short of whole); `pitch_height`'s short of whole `extent.height`, the value its suggestion makes smaller | section 7.2, decision 6 |
| A helix that moves nothing; a sliver of a last turn by its travel; past the reach, from the axis's foot | `invalid_input` | `extent` | section 7.2 |
| A pitch more than 100 times the profile's radius | `invalid_input` | `extent.pitch`, `pitch_height`'s the largest pitch that keeps it that the gate takes at its height; `height_turns`' `extent.turns`, the fewest turns that keep it that the gate takes | section 7.2 |
| A profile of more than 500 edges; more than 2000 side faces | `invalid_input` | `sketch`, `extent` | section 7.2 |
| OCCT can't build it; an empty result; an invalid one | `kernel_failed`, `invalid_result` | none | the request's refusals |
| More than one solid; a change of nothing | `kernel_failed` | none | S5, S7 |
| The sketch, or the base, failed or blocked | blocked | | M2.4 |

Turns that meet:

```json
{"code": "invalid_input", "message": "helix x0000001's turns meet: its profile is 2 mm tall along the axis, and its pitch is 1.5 mm, so each turn overlaps the next", "feature": "x0000001", "elements": [], "elements_total": 0, "parameter": "extent.pitch", "cause": null, "suggestion": "make the pitch more than 2 mm, or the profile shorter along the axis", "candidates": [], "ranking": [], "advice": null}
```

A turn a sliver short of whole, its end meeting its start (a strip from 1.75 to 2.25, 151 tall, at pitch 150 and height 149.999999; where the end starts at or above the start's top, the message ends "its end touches its start" or "its side passes its start just before its end"):

```json
{"code": "invalid_input", "message": "helix x0000001's turns meet: its height, 149.999999 mm, is all but 1e-6 mm of a turn of its pitch, 150 mm, so the last of its turn comes within 1e-7 mm of its start, and its profile is 151 mm tall along the axis, so its end overlaps its start", "feature": "x0000001", "elements": [], "elements_total": 0, "parameter": "extent.height", "cause": null, "suggestion": "make the height smaller, or move the profile farther from the axis, so the last of its turn stays clear of its start", "candidates": [], "ranking": [], "advice": null}
```

The turn forms (`pitch_turns`, `height_turns`) word it their own way: the derived value is the form's, and so is the suggestion.

A profile on its axis:

```json
{"code": "invalid_input", "message": "helix x0000001's profile reaches its axis: line na000004 lies on it, and a helix's profile must lie wholly off its axis, or the solid it sweeps is invalid", "feature": "x0000001", "elements": ["na000004"], "elements_total": 1, "parameter": "axis", "cause": null, "suggestion": "move the profile off the axis, or revolve it instead", "candidates": [], "ranking": [], "advice": null}
```

A part turn under the least, at the gate:

```json
{"code": "invalid_input", "message": "helix x0000001's last part turn is 0.000001 of a turn; a part turn must be at least 0.00001", "feature": "x0000001", "elements": [], "elements_total": 0, "parameter": "extent.turns", "cause": null, "suggestion": "make the turns 2, or at least 2.00001", "candidates": [], "ranking": [], "advice": null}
```

A sliver of a last turn by its travel, at the rebuild (a disc r 0.0001 at 0.0005 from the axis, at a pitch of 0.000001 in 1.00001 turns: a last part the gate takes, which moves its farthest point 2π · 0.0006 · 0.00001 = 3.77e-8 mm): `extent`, the message starting "helix x0000001's last part turn, 0.00001 of a turn, moves its farthest point 3.7" and ending "within OCCT's 1e-7 mm, a sliver OCCT builds wrong", and the suggestion "make the turns whole, or their last part larger".

### 7.5 Names

**An edge a turn** (decision 3) makes a face for each profile curve in each turn, so a name needs the turn. **The form** (decision 9): a source may carry a turn, written as a role is (N12), between its letter and its name, under the type words `helix` and `helix_cut` only, its name a sketch's element:

```text
source = ( "M" | "G" | "I" ) [ place ] " " [ role " " ] name
role   = … | "turn" count                 under `helix` and `helix_cut` only
count  = a digit 1 to 9, then digits      1 to 4294967295 (the gate alone caps the turns)
type   = … | "helix" | "helix_cut"
```

| Element of helix `x0000001` of sketch `s0000001` | Name |
|---|---|
| the side face swept by curve `c` in turn k | `x0000001.helix.Face(G turnk s0000001.sketch.Edge.c)` |
| the edge swept by point `v` in turn k | `x0000001.helix.Edge(G turnk s0000001.sketch.Vertex.v)` |
| the edge where turn k meets turn k + 1, over curve `c` | `x0000001.helix.Edge(G turnk s0000001.sketch.Edge.c)` |
| the vertex where turn k meets turn k + 1, over point `v` | `x0000001.helix.Vertex(G turnk s0000001.sketch.Vertex.v)` |
| a circle's seam in turn k, swept by its one vertex, which no point is (S4) | `x0000001.helix.Edge(G turnk s0000001.sketch.Vertex(U s0000001.sketch.Edge.c))` |
| the circle's vertex where turn k meets turn k + 1 | `x0000001.helix.Vertex(G turnk s0000001.sketch.Vertex(U s0000001.sketch.Edge.c))` |
| the start face, its edges, its vertices | `x0000001.helix.Face(M s0000001.sketch.Face1)`, `Edge(M s0000001.sketch.Edge.c)`, `Vertex(M s0000001.sketch.Vertex.v)`, a pad's bottom's |
| the end face, its edges, its vertices | `x0000001.helix.Face(G s0000001.sketch.Face1)`, `Edge(G s0000001.sketch.Edge.c)`, `Vertex(G s0000001.sketch.Vertex.v)`, a pad's top's, with no turn |

A turn's source is any element a sketch's profile names (S4): a curve, a point, or a circle's vertex, `Vertex(U … Edge.c)`, which a disc's seams need (the plan's spring has four, one a turn, and three vertices between turns, of its 9 edges and 5 vertices). The parser takes a turn only under `helix` and `helix_cut`, and under them it requires one where the element is a turn's: a `Face(G <curve>)`, or an `Edge(G <point or circle's vertex>)`, with no turn names nothing in a helix and is refused, saying to write the turn, as a hole's point source without its role is. A curve's turn under `Vertex`, or a point's or a circle vertex's turn under `Face`, is refused at its column, as N12 refuses a role's.

So:

- **A turn's elements keep their names** through any edit that keeps the turn: a pitch, a height that keeps the turns, the profile's size, the hand.
- **The end face and its edges have no turn,** so a fillet on the end's edge follows the end when the turns change from 4 to 5, and the edge where turns 4 and 5 now meet, which is new, is `turn4`: no reference moves silently to it.
- **A turn that goes is broken loudly:** turns from 4.5 to 4 remove turn 5, and a reference to it is `reference_broken` with candidates.
- **The kind word fixes the side** (N9): a helix's own boolean bites its sweep, so no `I` appears, as in a sketch feature's names.
- **FreeCAD's form** writes the turn as Silico's text before its source, as the hole's role. FreeCAD 1.1.3's AdditiveHelix keeps no element map (its shape's `ElementMapSize` is 0, probed on the CI VM in Helix 3), so it writes no op code of its own to read off; the form writes `PIP`, `TopoShapeOpCode`'s pipe, the operation that sweeps it (N13).

**The scheme** is the next after those on main: 9 if the helix is the next feature to name, a strict superset of 8. *Alternative* (decision 9): FreeCAD's `n/m` ranks with no grammar change, every side face renamed when the number of turns changes (`G2/4` becomes `G2/5`).

### 7.6 Patterns

`copies.features` takes `helix` and `helix_cut`, as it takes a hole: a pattern copies the helix's sweep step, its key reused (M6.3). A helix's anchor in the `pattern` read is its profile's centre placed, as a pad's.

### 7.7 Not in the first cut

- **Taper** (FreeCAD's angle, Fusion's *Angle*, SolidWorks' *Taper Helix*): FreeCAD builds a cone off Pappus's rigid meridian by about 1e-4 relative (testCone, testCircleQ1's 25°, H8), and its negative angle runs the positive cone backwards (H8n). A taper waits for its own probe and port.
- **Spiral and growth** (FreeCAD's `height-turns-growth`, SolidWorks' and Fusion's *Spiral*).
- **The twisted extrusion** (`N_Axis`, H9): an axis lies in the sketch (decision 5).
- **A start angle** (SolidWorks'): the profile is where it's sketched.
- **Variable pitch** (SolidWorks').
- **A helix curve** to sweep any profile along, and **threads** (hole's modelled threads), which build on this request.
- **More than 100 turns**, once the kernel's time is known (decision 10).

### 7.8 Tests and hand values

All in mm and mm³. The kernel's volume against Pappus is held to 1e-5 relative at scale 1 and above: section 2 saw 2.4e-7 for every case at scale 1, and up to 1.7e-6 for half a turn under its height. Below it, the fixed tolerances grow against the part (2e-5 at a hundredth), and the giant tests at e = 0.1 keep their own tolerance, 2 places on the volume over e³. Centres of mass and boxes are held absolutely, to 1e-5 of the part's box diagonal, since a centre on the axis is 0 and a relative bound means nothing there (FreeCAD's x̄ for H1's 2.5 turns is 3e-6, under the 3.4e-4 of its diagonal of 34.3).

- **The plan's spring:** a disc r 1 at 10, 4 turns at pitch 5: 80π² = 789.568352 (FreeCAD: 789.568538846), 6 faces, 9 edges, 5 vertices, its box x and y from −11 to 11 and z from −1 to 21 (the disc centred on z 0, rising 20; the exact box, held to the general bound until a probe of FreeCAD's `optimalBoundingBox(False, False)` on it shows how tight the sweep's box can be held; section 2's `BoundBox` is loose), its centre of mass (0, 0, 10) (FreeCAD: (0.000004, 0, 10)); and through the document, each of the three `extent` forms giving the same solid byte for byte (P 5 and H 20, P 5 and T 4, H 20 and T 4).
- **Turns:** 2.5 turns, 50π² = 493.480220 (5 faces), its centre of mass (0, 1.276423, 6.25) right-handed (r̄ for the volume 10.025, times the mean of sin θ over 5π, 2/(5π); FreeCAD's HAND: 1.276422); a quarter, 5π² = 49.348022; 30 at pitch 3, 600π² = 5921.762641 (32 faces); 100 at pitch 1.5 of a disc r 0.5 at 5, 250π² = 2467.401100.
- **Shapes:** a unit square at r 10, 80π = 251.327412, 18 faces; `testHelicalTubeCase`'s annulus, 10000π² = 98696.044011; `testCircleQ1`'s 8π² = 78.956835; `testRectangle` moved off the axis, 525π = 1649.336143; the giant tests for e = 10^k, k = −1 to 4, 42π e³, on a cylinder plus and minus; a half turn under its height, 80π = 251.327412.
- **A cut:** a rectangle r 9 to 11, 1 tall, 5 turns at pitch 3, from a cylinder r 10 h 30: 2905π = 9126.326659; a rectangle r 10 to 11, 1 tall, 2 turns at pitch 2, from a cylinder r 11 h 8: 926π = 2909.114797.
- **A fuse:** the spring on a rod r 9.5 h 30, its disc at (10, 5): 2707.5π + (160/3)π² + 22√3π = 9151.951769 (the disc's segment inside the rod, half-angle π/3, has area π/3 − √3/4 and first moment 10π/3 − 11√3/4 about the axis).
- **Hand and direction:** the hand by its absolute sense, not by comparing the two: right-handed, the 2.5 turns above have their centre of mass at y +1.276423, and left-handed at −1.276423 (FreeCAD's `LeftHanded = False` is +, HAND), so a swapped hand fails. `reversed` turns the helix end for end, the hand kept: right-handed and reversed, the 2.5 turns run from z 0 down to −12.5, their centre at (0, −1.276423, −6.25), the half-turn about the profile's radial line (+X) taking y to −y and z to −z.
- **The turns, exactly:** H 2.1 at P 0.7, a disc r 0.25 at 5, is 3 turns and 3 edges, 1.875π² = 18.505508, with no sliver refused: in floating point 2.1/0.7 is 3.0000000000000004 and `fmod` 2.2e-16, which would make a sliver or a fourth edge, where the nanometres give 2,100,000 = 3 · 700,000 exactly; P 0.1 and H 0.3, a disc r 0.04 at 5 (0.08 tall, under the pitch), 0.048π² = 0.473741, where floating point gives 2.9999999999999996 and a last part of 1 − 4e-16 that still makes 3 edges, so the test asserts what the kernel request receives (the fake kernel records it), n 3 and f 0, and its bytes equal to `pitch_turns` P 0.1, T 3; the three extent forms on H 2.1, P 0.7, T 3 give the same bytes. T 4.00000005 is refused as a sliver by the gate (FreeCAD drops it), T 4.000000001 too, and so is T 4.0000002 (FreeCAD builds it, 5 edges, OCCT's sliver wrong); T 4.00001 builds 5 edges, and T 4.5 is 5 edges.
- **Names:** on the real kernel, each row of section 7.5's table, the spring's four seams and three between-turn vertices among them (the circle's vertex with its turn); a chamfer on the end face's edge found again after the turns go from 4 to 5, on the edge at the new end (its centre moved one pitch along the axis); a reference to turn 5's face `reference_broken` with candidates after the turns go from 4.5 to 4; a fillet on a turn-2 edge found again after the pitch changes from 5 to 6, still on turn 2 (its edge's span along the axis moved from 5 to 10 above its point's height to 6 to 12); `Face(G <curve>)` with no turn refused by the parser under `helix`.
- **Refusals:** each of section 7.4's, with its message: P 2 against a disc 2 tall (touching) and P 1.5 (overlapping) refused at 4 turns and built at 0.5; P 2.0000002 built, just past the margin (a test's, never the protected oracle's: it's inside the silent band of "What Helix 3 found"); at P 1.5, T 1 and T 0.999999999 refused (its end face 6.9e-8 from its start, overlapping it in height), and T 0.9 built, 18π² = 177.652879, a tenth of a turn, 36°, between its end and its start; T 0.999999999 at P 3, above the extent, built, 0.999999999 · 20π² = 197.392088, so the sliver short of whole is refused only where the pitch is; and T 0.999 at P 1.5 built, 0.999 · 20π² = 197.194696, its end 0.069 mm from its start, so the sliver is no wider than the rule's 1e-7; a rectangle on the axis and one across it refused; a disc centred on the axis refused (FreeCAD's H10).
- **Far along the axis** (decision 8): H1's disc sketched 1000 up `y_axis` gives 80π² to 1e-5 (FreeCAD, its start offset 10⁷ out: −1.36e-4), its centre of mass (0, 0, 1010).
- **Patterns:** a `helix_cut` on a rod, patterned 3 about the rod's axis by 120° (a three-start thread, its pitch more than three times the profile's height), each copy its own turn names under `C1` and `C2`, the volume removed three times the one cut's.
- **Determinism:** every case rebuilt twice, byte for byte, on two workers and the pool, and in the oracle's determinism sweep (`every_oracle_case_builds_the_same_every_time_and_everywhere`, crates/silico-oracle/tests/determinism.rs: each case in `tests/oracle/helices.silico` rebuilt twice, its digests matching the committed `oracle-reference.json` on both platforms); the stress test's helix set (section 3).
- **The oracle** (`tests/oracle/helices.silico`, protected): each case built by FreeCAD 1.1.3's `AdditiveHelix` or `SubtractiveHelix` with `Mode` the extent's (0, 1, or 2), `Angle` 0, `LeftHanded` the hand (false for right, HAND), `Reversed`, and `Refine = False`, its `ReferenceAxis` a construction line along the sketch's axis starting at the profile's height, so FreeCAD's start offset is 0 as Silico's is (a case far along `V_Axis` would compare FreeCAD's lost digits, section 2's Δ).

  **As built (Helix 4):** 21 cases. The spring in each of the three extent forms (H1); the 2.5 turns right-handed, left-handed, and right-handed reversed (H3, HAND); a quarter turn (H12); 30 turns at pitch 3 (H13); the unit square (H4); `testCircleQ1` (by its pitch and turns), `testRectangle` off the axis, and `testHelicalTubeCase`'s annulus; the giant tests at e = 1, 10, and 100, and at e = 1 on a cylinder plus and minus (the kernel's tests take those at every e); the cut from a rod r 10 (H7), the cut of 2 turns from a rod r 11, and the fuse on a rod r 9.5 (H11); and TNP's `SubHelix`, held both sides to FreeCAD's asserted 991.3606 to four places. Every expected value is the formula above, worked again in `crates/silico-oracle/tests/helix_oracle.rs`. The harness (`features::load_helices`, `oracle.py`'s `helix`) takes a helix's axis only as a construction line of its sketch, and FreeCAD's build is refused unless its start sits within 1e-12 of the profile's size from the profile's height, so neither side's offset is compared. Each build is put through FreeCAD's boolean check (`Shape.check(True)`), so turns that touch, which `BRepCheck` calls valid, fail the case. Every case is compared to `Tolerance::HELIX`: 1e-5 relative on the volume and area, 1e-5 of the size on the box and centre. The giant tests stop at 100: at e = 10³ and 10⁴, FreeCAD 1.1.3's helix fails its own boolean check with `BOPAlgo GeomAbs_C0` on its sweep's edges and faces, though `BRepCheck` calls it valid. Silico builds the same sweep, so these stay kernel tests of the volume. e = 0.1 is held to its own looser tolerance (above), so it stays a kernel test too.

## Proposed steps

For the M6 plan's table; the numbers are given when the rows are merged into docs/roadmap/m6-features.md. The helix needs no sweep: FreeCAD's 1.1.3 helix is a `MakePipe` of the profile's face along a path the feature makes itself, with no path read from a sketch and no `MakePipeShell` (decision 11). Its stress step needs nothing but this note's decisions, so it can start beside any other.

| Step | Needs | Builds | Done when |
|---|---|---|---|
| Helix 1: the stress test's helices | This note's decisions 3 and 8 taken | **`stress.cpp`** gains a helix set built after the 605 cases, each from its own seed, by the recipe of section 7.3, written as a C++ function the kernel's request will share: radii 1 to 50, each profile at least 0.5 across, pitches above the profile's height, 0 to 30 turns with whole and part last turns and five from 45 to 100, both hands, both directions; discs, rectangles, and triangles; half rectangles straddling a coaxial cylinder's radius, fused to it or cut from it with the automatic fuzzy value, the cylinder spanning the helix (section 3). **`stress-reference.json`** gains their entries, protected, by addition with the maintainer's OK | **Ten runs** are byte-identical on each checked platform, and the two platforms agree. **The 605 entries** are unchanged, byte for byte. **Every case's volume** is within its bound of its closed form (section 3): a helix alone within 1e-5 of it, a fused or cut one within 1e-4 of its helix's own volume, each worked in the test from the case's own numbers, never from OCCT's measures of its parts |
| Helix 2: the helix in the kernel | Helix 1 | **The request:** `HelixSweep`, section 7.3: the profile's face, the axis, the pitch, n and f, the hand, and `reversed`, the solid and its history by turn and by profile element, refusals as data, the result checked valid after `ShapeFix_Solid`. **The fake kernel's** symbolic helix. **The time:** measured from 1 to 150 turns, setting decision 10's cap | **Hand values:** section 7.8's turns and shapes, through the request. **History:** each entry checked by hand on the spring and the square (4 turns: 4 side faces a curve, the start and end faces, the edges between turns). **Refusals:** a request OCCT can't build comes back as data, never a crash. **Determinism:** two workers and the pool agree byte for byte |
| Helix 3: the helix features (as built in #674, `pitch_height` first; the turn forms and their bytes after it, in #675) | Helix 2; the proportion (Planes 1, or here if the helix comes first) | **The types:** `helix` and `helix_cut` (section 7.1), read and written in canonical form; the gate (section 7.4); the profile's and the axis's checks (section 7.2); the turns worked out in integers. **The rebuild:** the faces step, the `HelixSweep` step, and the boolean step; S5, S7. **Names:** the turn role, naming scheme 9 (or the next), its proof `naming-scheme-9.silico`. **Patterns:** `copies.features` takes both. **ARCHITECTURE.md**'s *Numbers in the file* gains the proportion, if the planes haven't added it (an invariant's wording, for the maintainer). **Protected:** as *Protected files* lists them | **Section 7.8's values** through the document, on the real kernel. **References:** the end face's edge follows the end from 4 to 5 turns; turn 5's face is `reference_broken` with candidates after 4.5 to 4. **Refusals:** each of section 7.4's. **The three extent forms** give the same bytes |
| Helix 4: the oracle | Helix 3 | **`tests/oracle/helices.silico`,** protected, added by the maintainer with its `oracle-reference.json` entries: section 7.8's cases and TestHelix's at angle 0, TNP's `SubHelix`, and H1, H3, H4, H7, and H11; **the harness** translates each as section 7.8 says, and compares names' text where FreeCAD's form is read | **Every case** matches FreeCAD 1.1.3 in volume, area, centre of mass, box, counts, and validity, to a B-spline sweep's tolerance |
| Helix 5: the helix dialog | Helix 3, M5.8, the prototype's Coil approved | **Fusion's Coil laid out** for a sketch's profile (docs/ux/fusion.md, *Coil*): the profile's sketch, the *Axis* (picked in the sketch or the canvas), *Type* (the three forms), *Revolutions*, *Height*, *Pitch*, *Rotation* as the hand, and *Operation* Join or Cut, with SolidWorks' behaviour; the first pitch 1.1 × the profile's diagonal and height 3 × pitch, FreeCAD's proposal, which never meets itself | **OK** writes exactly what the typed `add_feature` would. **Turns that meet** are refused in the dialog with the refusal's words. **Cancel** restores the text byte for byte |

## Decisions

Open, each with a recommendation.

1. **A solid feature from a sketch and an axis.** **Recommended:** the helix is a solid feature that sweeps its sketch's profile, as FreeCAD's AdditiveHelix is, with the axis in the sketch as a revolve's. *Alternatives:* (b) SolidWorks' way, a helix curve then a sweep along it: needs sweep first, a curve feature with no solid, and the sweep's orientation modes to give what FreeCAD's Frenet gives for free; (c) Fusion's primitive Coil with a section of four shapes: no thread profile of your own.
2. **Two types.** **Recommended:** `helix` and `helix_cut`, as pad and pocket and revolve and groove, a cut's `base` required. *Alternatives:* (b) one type with an operation (Fusion's *Operation*, FreeCAD main's enum): a field no other sweep has; (c) FreeCAD's `Outside`, the common: no other feature has it either.
3. **An edge a turn.** **Recommended:** FreeCAD's angle-0 rule, one path edge a turn and one for a part turn. It holds Pappus to 2.4e-7 at any number of turns, where one unbroken path loses 0.25% at 100 turns and is invalid at 300 (section 2), and it's what FreeCAD's tests assert (TNP's 14 faces). It costs a name for each turn (decision 9). *Alternative:* one path, one face a curve and names a sweep's, for helices of a few turns only.
4. **Three extent forms, turns a proportion.** **Recommended:** `pitch_height`, `pitch_turns`, and `height_turns`, the two given values stored, the turns a proportion with nine decimals shared with the planes' `at` (construction-planes.md, decision 6), and the whole and part turns worked out in integers. SolidWorks, Fusion, and FreeCAD all offer the three, and a spring is specified by its turns. *Alternatives:* (b) pitch and height only, the dialog converting: an edit of the pitch then moves the turns, where the designer fixed them; (c) turns as any f64: `H/P` in floating point decides the number of edges, and so the names.
5. **Cylindrical, about an axis in the sketch.** **Recommended:** no taper, growth, start angle, variable pitch, or twisted extrusion in the first cut (*Not in the first cut*), each a field added later without changing these. *Alternative:* FreeCAD's angle from the start: its cones are 1e-4 off Pappus and its negative angle runs backwards (section 2), so a taper needs its own study.
6. **Turns that meet are refused.** **Recommended:** with a whole turn or more, or a turn short of whole by a sliver (its end within 1e-7 of its start), a pitch at most the profile's extent along the axis plus 1e-7 is refused (SolidWorks' Thread Guidelines). FreeCAD builds overlapping and touching turns as valid solids, the overlap counted twice (H5, H6), which no check of validity would catch. The rule is conservative for a profile that could nest into its next turn. **Amended (Helix 3):** short of a whole turn, the rule is the gap's least bound of section 7.2, whatever the pitch. *Alternatives:* (b) the exact test, the profile against itself moved a pitch along the axis, in 2D: nested profiles pass, at the cost of a polygon test the core doesn't have; (c) FreeCAD's warning only.
7. **The profile wholly off the axis.** **Recommended:** every point more than 1e-7 from the axis, stricter than a revolve's: FreeCAD's helix on the axis is invalid (AX_touch, so `testRectangle` is ported moved off it) and across it valid and wrong (AX_cross). *Alternative:* a revolve's rule, touching allowed, and the invalid result refused after OCCT builds it.
8. **FreeCAD's build, step for step, but for the start offset.** **Recommended:** the kernel builds FreeCAD 1.1.3's angle-0 helix (section 1, steps 1 to 12), the radius × 100, both `LimitTolerance`s with `Tolerance` 0.1, and `ShapeFix_Solid`, then checks the result valid as every result is, with one deliberate departure: the axis's point taken at the profile centre's height, so the × 10000 start offset is 0. The same solid in exact arithmetic, without FreeCAD's lost digits far along the axis (−1.36e-4 at 1000 mm, section 2). The tolerances came from bug reports against booleans with exact cylinders (#17113, #9377), and the oracle compares like with like where FreeCAD's offset is 0 (its harness gives FreeCAD an axis through the profile's height, a construction line, section 7.8). No `Tolerance` in the file. *Alternatives:* (b) FreeCAD's offset too: a helix sketched a metre up its axis off by 1e-4, silently; (c) the true radius and no fixes: cleaner, its tolerances untested against those bugs; (d) a `tolerance` field, FreeCAD's: a number no user can choose well. **Amended (Helix 4):** and but for the axis's length: Silico's direction is a unit one, where FreeCAD's is its line's end less its start (section 7.3, *The axis's length*).
9. **Turn names, scheme 9.** **Recommended:** a turn as a role in the source (`G turn2 s.sketch.Edge.c`), the end face's edges with no turn, so the elements of a turn keep their names through every edit that keeps the turn, and no reference moves silently to the edge between the old last turn and a new one. *Alternative:* FreeCAD's `n/m` ranks, no grammar beyond the type words, every side face renamed whenever the turns change. **Amended (Fable, 2026-12-12):** the grammar's count goes up to 2^32 − 1, and only the gate holds the cap, so raising the cap needs no new scheme.
10. **At most 100 turns, for now.** **Recommended:** a cap of 100 in the gate, where FreeCAD 1.1.3 builds in 0.3 s, below the cliff it shows between 150 (0.2 s) and 200 (21 s) turns, 300 taking 279 s against the worker's 60; Helix 2 measures Silico's own kernel and finds the cliff's cause, and the cap is raised to what it shows. *Alternative:* FreeCAD's `INT_MAX`: a request that holds a worker until it's killed. **Amended (Fable, 2026-12-12):** Helix 2 found the cause (section 7.3, *The cliff*): the path's angle rounding, which reaches the tolerance at about 143 turns whatever the radius, so a turn count is the right shape for the cap. The kernel takes 150; the gate's cap stays 100, and can be raised to 150 by a constant, with new protected stress entries; past about 160 needs a change to the path, which must not move the turns already allowed.
11. **The helix needs no sweep.** **Recommended:** the plan's helix row drops "Sweep" from its needs, and its stress step starts when this note's decisions are taken. FreeCAD 1.1.3 has no auxiliary spine and reads no path from a sketch (section 1); the roadmap's "swept with an auxiliary spine" is FreeCAD before `c7d85ff9d9` (2024-03). *Alternative:* keep the plan's order.
12. **`hand` as a word.** **Recommended:** `"right"` or `"left"`, a thread's words (SolidWorks' Thread, Fusion's Thread), defined by the right-hand rule about the direction of advance. *Alternatives:* FreeCAD's `left_handed: false`; SolidWorks' helix's Clockwise and Counterclockwise, whose meaning depends on where you look from.

## Protected files the implementation touches

For the maintainer's approval, by addition, and the scheme bump's one-line edits; nothing else protected changes.

- `tests/determinism/stress-reference.json`: the helix set's entries, the 605 unchanged (Helix 1); `tests/determinism/README.md` is not protected and says what the set covers.
- `crates/silico-core/tests/contract/document-schema.json`: the `helix` and `helix_cut` types; `copies.features` taking them; the `ElementName` description gaining the turn; the `Axis` description gaining one sentence, a helix's axis too, its old text kept as a byte-for-byte prefix (here and in the three snapshots below that carry it); the proportion, if the planes haven't added it; with the turn forms, `HelixExtent`'s `pitch_turns` and `height_turns`, and its description gaining a line, its old text kept as a byte-for-byte prefix (here and in `add_feature.json`, `remove_feature.json`, and `tools.json`).
- `crates/silico-core/tests/contract/commands/add_feature.json` and `remove_feature.json`: the two types.
- `crates/silico-core/tests/contract/naming-scheme-9.silico`, new: a spring, a thread cut, a part turn, a pattern of a helix, and a chamfer on an end edge and on a turn's edge, saved by `silico fmt` on the real kernel.
- **The scheme bump's one-line edits** (8 → 9), as scheme 8's were (`f6591713`): `"naming": 8` → `9` in the six documents of `tests/golden/` (`chamfered-box`, `example`, `fused-boxes`, `plate-with-boss`, `plate-with-holes`, `pointed-cone`); the scheme in `crates/silico-core/tests/contract/commands/examples/version/result.json`, and `commands/examples/replace_text/refused-no-naming.json`'s suggestion (its request and result hold `"naming": 5` on purpose and stay); and the `NamingScheme` enum and its description in `crates/silico-core/tests/contract/document-schema.json`.
- `crates/silico-mcp/tests/contract/tools.json`: `add_feature`'s and `remove_feature`'s schemas as the core's snapshots build them, and the `PATTERNS` tip's "`copies` names a `hole` to copy as it names a pocket" gaining the helix, every old byte kept.
- `tests/oracle/helices.silico`, new, and `tests/determinism/oracle-reference.json`'s entries for it.
