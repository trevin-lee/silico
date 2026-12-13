# Sweep

The port note for sweep (docs/roadmap/m6-features.md, place 5, after draft), written before its steps as CLAUDE.md's *Port behavior, not lines* and the plan's *Study* require. FreeCAD calls it Pipe (`AdditivePipe`, `SubtractivePipe`); SolidWorks calls it Swept Boss/Base and Swept Cut, Fusion Sweep. Silico's word is the maintainer's (decision 1). The loft (docs/ports/loft.md) shares this note's end caps, its cut, and its naming questions, and refers to them here.

## Sources

- **FreeCAD 1.1.3** (tag `1.1.3`, `145529fe74`, the oracle's): `src/Mod/PartDesign/App/FeaturePipe.cpp` (810 lines; "FP:n" below is its line n), `src/Mod/Part/App/TopoShapeExpansion.cpp` (`makeElementPipeShell`, `prepareProfiles`), `src/Mod/PartDesign/App/FeatureSketchBased.cpp`, and their tests (§5). Main (`876271d660` and later) is cited only where it moved on.
- **OCCT 7.9.3** (pinned), with Silico's patches 0001 to 0006: `BRepOffsetAPI_MakePipeShell`, `BRepFill_PipeShell`, `BRepFill_SectionPlacement`, `GeomFill_CorrectedFrenet`, and `BRepOffsetAPI_MakePipe`.
- **Probes,** on the CI VM, x86-64 Linux, 2026-12-12: `fcprobe.py` and `fcprobe2.py`, every case of §2 built by FreeCAD 1.1.3's PartDesign Pipe headless (`freecadcmd` from the oracle's pixi environment), its sketches attached to the body's origin planes; and `sweepprobe`, a program that links Silico's deterministic OCCT alone (the recipe's build, 7.9.3 with patches 0001 to 0006), building each case 50 times from fresh input in each of three processes. The three programs' source is in this note's pull request.
- **The stress test** (`tests/determinism/stress.cpp`, its reference `tests/determinism/stress-reference.json`), for what it proves of OCCT's sweeps today (§7, *The stress test*).
- **SolidWorks' Sweep and Fusion's Sweep,** from their published help, written into docs/ux/solidworks.md (§5, *Sweep*) and docs/ux/fusion.md (*Sweep*) with each source.

## 1. What FreeCAD 1.1.3 does

### `PartDesign::Pipe` (FeaturePipe.cpp)

`AdditivePipe` and `SubtractivePipe` are one class, `Pipe`, a `ProfileBased` feature: a `Profile`, the base feature before it, `Refine`, and these of its own (FP:67–101):

- `Spine`, the path: a feature and its sub-elements. `SpineTangent` ("Include tangent edges into path") is declared and unused: the code that would read it is commented out (FP:659–708, `getContinuousEdges`).
- `Mode`, the profile's orientation along the path: `Standard`, `Fixed`, `Frenet`, `Auxiliary`, `Binormal` (FP:60), with `AuxiliarySpine`, `AuxiliarySpineTangent` (unused), `AuxiliaryCurvilinear` (true), and `Binormal` (a vector) for the last two.
- `Transition`, what happens at a corner of the path: `Transformed`, `Right corner`, `Round corner` (FP:59), `Transformed` by default.
- `Transformation`, `Constant` or `Multisection`, with `Sections`, more profiles along the path. `Linear`, `S-shape`, and `Interpolation` are listed (FP:61–62) and do nothing: their laws were removed in 2015 (`45861b4f92`) and the code is commented out (FP:317–337).

**`execute`** (FP:120–615), in order:

1. **The profile** (`getSectionShape`, FP:126–147): a sketch whole (unless a vertex of it is picked), or a feature's picked sub-element (a face, or a vertex). Its wires each start a *wire section* (FP:152–175); a profile with no wire may be one vertex (FP:245–259), and then it needs a `Multisection` section (FP:261–266).
2. **The path** (`buildPipePath`, FP:710–765): the picked edges, or the whole sketch, joined by `makeElementWires`. Nothing checks that they make one chain: the wire builder joins what it can (docs/ports/profile.md, §1), and `BRepOffsetAPI_MakePipeShell` is given `TopoDS::Wire(path)`, which throws when the edges made a compound of several wires, with the bare message "TopoDS::Wire" (§2, S16). "Path must not be a null shape" (FP:339–344, `4df6373457`) when it gives nothing. A branch isn't a compound: the wire builder keeps one chain through it and drops the rest, silently (§2, S20).
3. **Sections** (FP:274–316): each section's wires are added to the wire sections in order, so a section must have as many wires as the profile ("Multisections need to have the same amount of inner wires as the base section"), or be one vertex, the last.
4. **One shell per wire section** (FP:355–420): `BRepOffsetAPI_MakePipeShell(path)`, set up by `setupAlgorithm` (FP:617–656): `SetTolerance(Precision::Confusion())`, so 1e-7 in 3D and OCCT's defaults for the rest (a boundary tolerance of 1e-4, an angular one of 1e-2); the transition (`SetTransitionMode`; the angle past which a joint of the path is a corner is `SetTransition`'s `Angmin`, 1e-2 rad by default, BRepFill_PipeShell.hxx:167, which FreeCAD leaves); the mode (`Standard` sets nothing, which is OCCT's corrected Frenet; `Fixed` is `SetMode(gp_Ax2(origin, +z, +x))`, the global axes whatever the sketches; `Frenet` is `SetMode(true)`; `Binormal` is `SetMode(gp_Dir)`; `Auxiliary` is `SetMode(wire, curvilinear)`). Each wire is `Add`ed with OCCT's defaults, `WithContact` and `WithCorrection` false: the profile is swept where it lies, neither moved onto the path nor turned square to it. "Pipe could not be built" when the maker isn't ready (`!IsReady()`, FP:380: no section was added); a build that fails throws `StdFail_NotDone`, caught with OCCT's message (FP:607). The shell's names come from the maker's history, its sources the profile's wires alone, not the path (`makeElementShape(mkPS, wires, PSH)`, FP:386–388).
5. **The ends** (FP:390–494): a shell that isn't closed (an open path) gets its end wires from `Simulate(2)`, the sections at the path's two ends, **not the profile**: "the shell begins always at the spine and not the profile" (FP:177–182). Each end is a planar face (`makeElementFace`), or, if the end wires aren't in a plane, a B-spline or filled face (#23265). The shells and the ends are sewn at 1e-7 (`BRepBuilderAPI_Sewing`), and each shell of the sewn result made a solid, **turned outward** if the classifier finds infinity inside it (FP:503–512, `a727a9b93d`). Several solids are fused (FP:520–525).
6. **The boolean** (FP:527–605): with no base, the solid itself, or for a subtractive pipe "Pipe: There is nothing to subtract from" (`cdfe908c52`); with a base, a fuse or a cut with the body's fuzzy value, then the one-solid rule ("Result has multiple solids", `4ac7f57ac4`), refine, and `getSolid`.

**What it doesn't check:**

- That the path starts on the profile's plane, or anywhere near the profile: OCCT places the profile at the point of the path it finds for it (below) and sweeps the whole path, both ways from there.
- That the path is smooth: a corner is handled by `Transition`, and the default, `Transformed`, gives a shell that crosses itself (OCCT's own words, below), valid and of the wrong volume (§2, S6).
- That the swept solid doesn't cross itself: a profile wider than the path's radius of curvature, or a path that comes back on itself, gives whatever OCCT's shell gives, sewn and solidified: inside out (S12), invalid (S12c), or valid with its overlap counted twice (S23).
- That the result is valid: no `BRepCheck`, no volume check, only the classifier's orientation and `getSolid`. The feature's status is `Valid` in every one of those cases.

### OCCT's `BRepOffsetAPI_MakePipeShell` (7.9.3)

`BRepFill_PipeShell` sweeps each section along the spine by a *location law* (the spine and a trihedron mode) and a *section law*, and builds the faces with `BRepFill_Sweep` (BRepFill_PipeShell.cxx:620–800).

- **Modes** (the header): the corrected Frenet trihedron by default ("If no mode are set, the mode use in MakePipe is used"); `SetMode(true)` Frenet; `SetMode(gp_Ax2)` fixed, "all sections will be parallel"; `SetMode(gp_Dir)` a fixed binormal, "Angular relations between the section(s) and <BiNormal> will be constant"; a support shape; an auxiliary spine; `SetDiscreteMode`. `GeomFill_CorrectedFrenet` finds a planar curve's plane (`FindPlane`) and holds its correction constant on it, and `BRepFill_LocationLaw` joins each edge's law to the one before; on a path in one plane, `Standard`, `Frenet`, and the plane's normal as `Binormal` swept alike in every probe, with no flip at an inflection (§2, S13 and S14).
- **Where a section sits** (`Add(Profile, WithContact, WithCorrection)`): "Correspondent point on spine is computed automatically" (`BRepFill_SectionPlacement`): the point of the spine nearest the section, or where the section's plane meets it. The section keeps its place and angle relative to the trihedron there; `WithContact` would move it onto the spine, `WithCorrection` turn it square. The sweep covers the whole spine, carrying the section's offset from it (S7b, S7c).
- **Corners** (`SetTransitionMode`): "Transformed: discontinuities are treated by modification of the sweeping mode … This mode assumes building a self-intersected shell"; "RightCorner: … Two pieces of the pipe … are extended and intersected at a fracture of the spine", valid "if intersection of two pieces of the pipe … is connected and planar"; "RoundCorner: … the corner is treated as rotation of the profile around an axis which passes through the point of the spine's fracture", which "will assuredly provide a good result only if a profile was set with option WithCorrection = True", which FreeCAD never sets.
- **Status** (`GetStatus`): `PipeDone`, `PipeNotDone`, `PlaneNotIntersectGuide`, `ImpossibleContact`. The last two are for guides and contact; a failed sweep along a spine is `PipeNotDone`, naming nothing.
- **History** (`BuildHistory`, BRepFill_PipeShell.cxx:1231–1500): `Generated(profile edge)` is the edge's *tape*, every face it sweeps along the whole spine, one per spine edge; `Generated(profile vertex)` the rail of edges its vertex sweeps; `Generated(spine edge)` the faces swept along that edge, one per profile edge; `Generated(spine vertex)` the section edges at that vertex (or, with a round corner, faces). So every wall face is generated twice, once from its profile edge and once from its spine edge. `FirstShape` and `LastShape` are the end wires. `ErrorOnSurface` is the approximation's error.
- **`MakeSolid`** closes a shell whose end wires are closed with planar faces (`PerformPlan`), or fails; FreeCAD doesn't call it, building its end faces itself (step 5).

`BRepOffsetAPI_MakePipe(spine, face, mode)`, the older call, sweeps a whole face, holes and all, into a solid with its caps, its history the face's, its trihedron one of `GeomFill_Trihedron`'s (corrected Frenet by default), with no transitions. The stress test's kind 9 builds it (§7, *The stress test*); FreeCAD's PartDesign doesn't call it.

## 2. Edge cases, probed

### FreeCAD 1.1.3

PartDesign Pipe, `Refine` false, every profile and path a sketch on an origin plane of the body: the profile on XY at the origin, the path on XZ (its sketch x is global x, its y global z). Each row is the feature's status, BRepCheck's verdict of its shape, the volume, and the face, edge, and vertex counts. "By hand" is the volume the sweep should have. Every row whose status is `Valid` is a solid FreeCAD hands on as the body's.

| Case | FreeCAD 1.1.3 | By hand | What Silico must do |
|---|---|---|---|
| S1, TestPipe: circle r 1 along a line 1 | valid, 3.141593, 3/3/2 | π | Build it |
| S2, TestPipe's subtractive: the same through a 10 × 10 × 1 pad | valid, 96.858407, 7/15/10 | 100 − π | Build it |
| S3: circle r 2 along a line 50 | valid, 628.318531 | 200π | Build it |
| S4: circle r 2 along a quarter arc r 20 | valid, 394.784176, 3/3/2 | 40π² by Pappus (4π × 10π) | Build it |
| S4b: the same arc drawn from its other end | the same, to the last digit | 40π² | Build it, whichever way the path's curve runs |
| S5: line 30, tangent quarter arc r 10, line 20 | valid, 825.710619, 5/7/4 | 4π(50 + 5π) | Build it |
| S9: oblique, the path at 45° to the profile's plane, 10√2 long | valid, 125.663706 | 40π by Cavalieri: the profile kept at its angle, its height 10 | Build it |
| S10: rectangle 4 × 2 along the quarter arc r 20 | valid, 251.327412, 6/12/8 | 8 × 10π | Build it |
| S11: annulus r 2 and r 1 along a line 10 | valid, 94.247780, 4/6/4 | 30π | Build it: a tube |
| S8: closed path, a circle R 20 on XZ, the profile r 2 at (20, 0, 0) | valid, 1,579.136704, 1/2/1 | 160π², a torus | Build it |
| S8b: closed path, a 40 × 40 rounded rectangle, corners r 10 | valid, 1,794.878001, 8/16/8 | 4π(80 + 20π) | Build it |
| S8c: S8 with the profile at (−20, 0, 0), away from the circle's seam | the same as S8 | 160π² | Build it |
| S8 with an annulus r 2 and r 1 (M6.S1's port review, FreeCAD 1.1.3 on the CI VM) | valid, **1,579.136704** = 160π², 1/2/1: **the hole filled,** a solid torus | 120π², a tube | Build the tube: FreeCAD's regression (`a2c5788a98`, §4), not copied; M6.S4's oracle checks this case by hand |
| S13: square 4 offset 5 from the path (x 3 to 7), along the quarter arc r 20 from the origin, `Standard` | valid, 376.991118 | 120π, by Pappus about the arc's axis | Build it (`follow`): the path starts on the profile's plane, outside the profile (decision 3) |
| S13, `Frenet`; S13b, `Binormal` (0, 1, 0), the path's plane's normal | the same as `Standard` | 120π | One orientation, `follow` |
| S13, `Fixed` | valid, 320, box x to 27 | 16 × 20 by Cavalieri: the square translated, never turned | Build it (`fixed`, decision 4) |
| S14: an S-curve, two tangent 30° arcs r 20 curving opposite ways, a square 2 offset 2, `Standard` and `Frenet` | both valid, 83.775804 | 80π/3: the square inside the first arc's turn and outside the second's, no flip (flipped, it would be 24π or 88π/3) | Build it, with no flip at the inflection |
| S7: profile mid-path, a line from z −10 to 20 | valid, 376.991118, z from −10 | 120π: the whole path, both ways from the profile | Refuse: the path starts at the profile (decision 3) |
| S7b: path off the profile, z 5 to 25 | valid, 251.327412, **z 0 to 20** | 80π, the path's shape carried to the profile | Refuse, as S7 |
| S7c: path beside the profile, x = 10, from the profile's plane | valid, 251.327412, at x = 0 | 80π | Build it: the path starts on the profile's plane, and the profile keeps its offset (decision 3) |
| **S6: a 90° corner,** lines 30 and 20, `Transformed` (the default) | **valid, 376.991118** = 120π, 4/5/3 | 200π (mitred), or 200π + 8π/3 − 32/3 (rounded) | Never build it: valid and wrong (decision 5) |
| S6c: the same with a square 4, `Transformed` | **valid, 480** = 16 × 30; its tool shape invalid | 800 | As S6 |
| S6, `Right corner` | valid, 628.318531, 4/8/6 | 200π: each leg mitred at the bisecting plane, so each is its profile times its axis | Refuse now; a mitre later (decision 5) |
| S6b: square 4, `Right corner` | valid, 800, 8/18/12 | 16 × 50 | As S6 |
| S6d: a 120° corner, `Right corner` | valid, 628.318531 | 200π | As S6 |
| S17: a closed square path 20 × 20, circle r 1 at a side's middle, `Right corner` | valid, 251.327412, 4/16/12 | 80π | As S6 |
| S6, `Round corner` | valid, 626.029444, 5/10/5 | 200π + 8π/3 − 32/3: the two cylinders, less their overlap inside the corner (a quarter of a Steinmetz solid, 32/3), and a quarter ball r 2 outside it | As S6 |
| **S12: too tight,** circle r 5 along a quarter arc r 3 | status `Valid`, BRepCheck valid, **volume −370.110165**: inside out | (by Pappus, 37.5π² if it didn't cross itself) | Refuse before the kernel: the profile reaches past the arc's axis (decision 6) |
| S12b: exactly tight, circle r 3 along the arc r 3 | valid, 133.239659, 3/3/1 | 13.5π², the arc's axis touching the profile's edge | Build it: a profile may touch the axis at a point, as a revolve's may (M3.6) |
| S12c: too tight, a square 10 (x 1 to 11) along a quarter arc r 5 from the origin about (5, 0): it reaches 11 toward the centre, 6 past the axis | status `Valid`, **BRepCheck invalid,** 157.079633 | | Refuse, as S12 |
| **S23: a path that comes back past its start,** line 20, an arc r 10 through 270°, a line 9 ending 1 from the first line | **valid, 956.601012** | 4π(29 + 15π) = 956.601012: the profile times the path's length, the overlap counted twice | Build it as FreeCAD does, a known wrong result: no exact rule of the core's sees it, and the check that does costs hundreds of times the sweep (decision 6, as amended) |
| S15: an open profile, a line | "Geom_RectangularTrimmedSurface::V1==V2" | | Refuse, as a pad's profile is (M3.5) |
| S16: a path of two disjoint lines | "TopoDS::Wire" | | Refuse, naming the ends that don't meet |
| S20: a path branching in a T | valid, 62.831853 = 20π: **one chain kept, the branch dropped** | | Refuse, naming the point where three curves meet |
| S18: subtractive, no base | "Pipe: There is nothing to subtract from" | | Refuse at the gate: a cut needs a base |
| S19: a profile of two separate circles | valid, **two solids,** 20π | | Refuse, as a pad of two regions (M3.6, decision 3) |
| S21, S22: `Multisection`, a square to a square turned 45°, and circle r 2 to r 4 along a line 20 | valid, 288.758057; valid, 586.430629 = 560π/3 | the frustum's 560π/3 | Not in the first sweep: a loft along a path is a later field |

### Silico's OCCT

`sweepprobe`, on Silico's OCCT, each case built 50 times from fresh input in each of three processes. **Every case gave the same bytes 50 times in 50, and the three processes the same output,** including the wrong ones. Two calls: `MakePipeShell` as FreeCAD sets it up (tolerance 1e-7, the transition, the mode), one for each of the profile's wires, each closed by `MakeSolid`, a hole's solid taken from the outer's; and `MakePipe` of the profile's face (§1). After BRepCheck, each result was put to `BRepAlgoAPI_Check`'s self-interference test ("overlaps" where it fails).

| Case | `MakePipeShell` | Its faces | `MakePipe` of the face | By hand |
|---|---|---|---|---|
| circle r 2 along a line 50 | valid, 628.318531 | 2 planes, a cylinder | the same | 200π |
| circle r 2 along a quarter arc r 20 | valid, 394.784176 | 2 planes, a torus | the same | 40π² |
| circle r 2 along line 30, arc r 10, line 20 | valid, 825.710619, 5/7/4 | 2 planes, 2 cylinders, a torus | the same | 4π(50 + 5π) |
| square 4 along the same | valid, 1,051.327412, 14/28/16 | 12 planes, 2 cylinders (the arc's inner and outer walls; its top and bottom are planes) | the same | 16(50 + 5π) |
| annulus r 2 and r 1 along the same | valid, 619.282964 | as the circle's, twice | valid, 619.282964, one solid, 8/14/8 | 3π(50 + 5π) |
| closed circle R 20 (torus) | valid, 1,579.136704, 1/2/1 | a torus | the same | 160π² |
| the S-curve, square 2 offset 2: standard, Frenet, binormal +y | each valid, 83.775804; standard's and Frenet's bytes identical | 6 planes, 4 cylinders | the same | 80π/3 |
| square 4 offset 5 along the arc r 20, fixed | valid, 320 | 4 planes, 2 B-splines | **valid, 376.991118 = 120π: `GeomFill_IsFixed` isn't FreeCAD's `Fixed`** | 320 |
| 90° corner: transformed | valid, 376.991118, **overlaps** | one face a surface of extrusion | as transformed, whatever the mode asked | 200π |
| 90° corner: right corner; 120°; a closed square path | valid, 628.318531; 628.318531; 251.327412 | planes and cylinders | **wrong and overlapping** (120π, 80π, 0): `MakePipe` has no corners | 200π; 200π; 80π |
| 90° corner: round corner | valid, 626.029444 | 2 planes, 2 cylinders, a surface of revolution | as transformed | 200π + 8π/3 − 32/3 |
| square 4, 90° corner: right corner; transformed | valid, 800; **invalid, 384, overlaps** | 10 planes | invalid, 480, overlaps | 800 |
| S23, the path back past its start | **valid, 956.601012, overlaps** | | the same | 4π(29 + 15π), the overlap counted twice |
| too tight, circle r 5 along an arc r 3 | **valid, +370.110165, overlaps** (`MakeSolid` orients it; FreeCAD's sewing left it inside out, −370.11) | | the same | |
| too tight, S12c's square (by the tests review) | **invalid** | | | |
| square 10, x −11 to −1, along S12c's arc r 5 (reaching away from its centre; by the tests review) | valid, 1,727.875959, check clean | | | 550π, by Pappus (its centre 11 from the axis) |
| square 4, x −1 to 3, along an arc r 3 about (3, 0) from the origin: its edge x = 3 lies on the arc's axis, reaching exactly 3 (by the tests review) | **not done** (`PipeNotDone`) | | | |

What it shows:

- **The sweep of a profile along lines and arcs is exact:** its walls are planes, cylinders, and tori, so its volumes are Pappus's and Cavalieri's to 1e-6, and the same as FreeCAD's to the digits printed. Only `fixed` along an arc approximates (two B-spline walls), and its volume is still exact.
- **`BRepAlgoAPI_Check`'s self-interference test caught every crossing case** (transformed corners, S23, too tight) and passed every right one; but it costs hundreds of times the sweep (§7, *The stress test's sweeps*), so it is the probes' referee for the core's rules, not a rebuild's check (decision 6, as amended).
- **`MakePipe` isn't FreeCAD's construction:** its fixed mode isn't FreeCAD's `Fixed`, and it has no corners. `MakePipeShell` is (decision 7).
- **History:** `MakePipeShell`'s `Generated` gives each profile edge one face for each path curve (3 along line, arc, line; for the square, each of 4 edges 3 faces), each path curve one face for each profile edge, and each path joint one section edge for each profile edge (§3). At a corner the joint generates more: 4 for a circle's one edge with a right corner, 3 with a round one, so a corner's names need more than §3's table, one more reason corners wait (decision 5). A closed path has no `FirstShape` or `LastShape`.

## 3. Topological naming

### What FreeCAD does

`makeElementShape(mkPS, wires, PSH)` (FP:386–388) names each shell's elements from `BRepOffsetAPI_MakePipeShell`'s history, its sources the profile's wires: a wall face is generated from its profile edge (`Edge1;:G;PSH`), a rail edge from its profile vertex (TopoShapeExpansion's test, `Vertex1;:G;PSH;:H2:7,E`, `tests/src/Mod/Part/App/TopoShapeExpansion.cpp:1822`). The path isn't a source, so the faces one profile edge sweeps along a path of several curves share that one source, told apart only by their order in OCCT's list. The ends are named from their faces after sewing (#23265), and the boolean names as a pad's does, with `FUS` or `CUT`. `testPartDesignElementMapPipe` counts a unit square swept along a unit line: 26 names, 6 faces, 12 edges, 8 vertices; `testPartDesignElementMapSubPipe` 44 names on the cut box; `testPD_TNPSketchPipeSketchMove` is `pass # TODO`.

### What Silico names

OCCT's history gives each wall face two sources, its profile edge and its path curve, and Silico's grammar already writes an element with two sources (N1's `c.Edge(G a, G b)`). So, proposed (the step's naming scheme, decision 8):

| Element | Its sources | Its name |
|---|---|---|
| a wall face | the profile edge it sweeps, along the path curve it follows | `w0000001.sweep.Face(G s0000001.sketch.Edge.<profile curve>, G s0000002.sketch.Edge.<path curve>)` |
| a rail edge | the profile point it sweeps, along the path curve | `…Edge(G s0000001.sketch.Vertex.<point>, G s0000002.sketch.Edge.<path curve>)` |
| a section edge at a joint of the path | the profile edge, at the path's point | `…Edge(G s0000002.sketch.Vertex.<path point>, G s0000001.sketch.Edge.<profile curve>)` (the builder writes a vertex's source before an edge's, then by input: the profile's sketch before the path's) |
| a vertex at a joint | the profile point, at the path's point | `…Vertex(G s0000001.sketch.Vertex.<point>, G s0000002.sketch.Vertex.<path point>)` |
| the start face | the profile's face, swept from | as a pad's start: the profile's region, `modified` (M3.6, S4) |
| the end face, its edges and vertices | the profile's, at the path's end (`LastShape`) | as a pad's top: `G` from the profile's region, its edges and vertices from above |
| a closed path's seam | the profile's edges and points at the path's start (`FirstShape`) | a closed path's spine starts at one of its own points, never mid-curve (§7), so its seam is a joint's section edge, named as any joint's; a circle path's point is its vertex at angle 0, `s0000002.sketch.Vertex(U s0000002.sketch.Edge.<circle>)` (M3.6, S4) |

**An open path's two ends are never a source** (a closed path's first point is a joint like any other, and keeps its answers). OCCT's `Generated` answers for every vertex of the spine, its first and last too (BRepFill_PipeShell.cxx:1446–1504), with the section edges there, which are the start and end rims. The core drops those two answers when it pairs the history (below): the start and end faces, their edges, and their vertices take the table's one-source forms (as a pad's start and top), and are exempt from the pairing below. Otherwise the end rim would be named from the path's last point, and a line added there, tangent, would turn that point into a joint whose section edge took the rim's name: a fillet on the rim would move silently to a seam in the middle of the sweep.

A wall face's name then survives what a sweep is for: a path's later curve lengthened, a curve added before or after it, a fillet added to the path at a joint (which adds an arc and leaves every other curve's ID), the profile resized. A face named by its profile edge alone would be renamed, its rank among that edge's faces changing, whenever a curve is added to the path before it. Each wall face, rail, section edge at a joint, and vertex at a joint must have both its sources, since OCCT's `Generated` answers one source at a time. The worker reports OCCT's answers alone (what each profile edge and vertex, path curve, and path point generated, the path's ends included, and an open path's start and end faces), and the core pairs them, by the result's topology (`History::paired_path_sweep`): a wall face is in `Generated(profile edge)` and in `Generated(path curve)`; a profile edge's section edge at a point is the one of that point's that bounds one of its walls; a path curve's rails are the rails that bound its walls; and a profile vertex's vertex at a point is the one its rails and that point's section edges share. A history the core can't pair, or whose pairs break the rule, is a history fault (`History::path_sweep_fault`), as `History::sweep_fault` is for a pad's. **Amended in M6.S2's review:** this note said the kernel pairs them and drops the ends, which put naming decisions in the worker, against ARCHITECTURE.md's invariant 2 (workers report raw history; naming lives in the core): the architecture review found it, a skeptic confirmed it, and the pairing moved to the core, where a later naming scheme can change it without a worker change. A revolve's worker history still reports an element on its axis once (`capture_sweep`'s `LastShape` skipped where it is the `FirstShape`), a smaller choice of the same kind; it isn't a precedent to extend, and moving it to the core is a later cleanup.

**A profile point on an arc's axis** (S12b, a profile touching the axis at a point, as a revolve's may): its rail along that arc is a point, an edge whose one vertex is the one before, so its vertex stays where it was, the start's or an earlier joint's, and the point at the arc's end has no vertex of its own (M6.S2's break-it: OCCT gives one vertex for both). The core's pairing reports the vertex once, at the first point it's at, from the profile and from the path (OCCT's answers give it at both), and the core walks each profile point's rails by the result's topology (`History::vertex_chain`); the result has that many fewer vertices, as a revolve's point on its axis has no end apart from its start.

**FreeCAD's form** writes the op code `PSH` and the profile source alone, as FreeCAD's own names do; it orders sources and isn't stored (as N12's hole roles do).

## 4. FreeCAD's history

`git log --follow 1.1.3 -- src/Mod/PartDesign/App/FeaturePipe.cpp` has 72 commits, 24 with "fix" in their subject (76 on main at `876271d660`). These change behavior:

| Commit | What | In Silico |
|---|---|---|
| `e7803eca61` (2015) | PartDesign's pipe: profile, spine, mode, transition | The feature (§7) |
| `0db83e816a`, `68d172687b` (2015) | A profile with inner wires, one shell per wire | A profile's holes make a tube (S11); the kernel sweeps each loop and faces the ends on them together (§7, decision 7) |
| `a727a9b93d` (2015) | Inverted pipes: the classifier turns an inside-out solid outward | The kernel refuses an inside-out result, never turns it (`checked_result`): S12's inside-out solid is a crossing, not an orientation |
| `ef11b75c79` (2015) | The tool's orientation and placement | The sweep is built in the profile's sketch's place, as a pad's |
| `45861b4f92` (2015) | `Linear` and `S-shape` scaling removed | No scaling |
| `2b750c2acf` (2017) | A closed path | A closed path (S8) |
| `47cd41f25c` (2017, #3146) | A crash in the sweep; an auxiliary spine shadowed | Refusals are data; no auxiliary spine |
| `4df6373457` (2020, #4158) | A crash on a deleted path: "Path must not be a null shape" | The gate refuses a path that isn't a sketch before it (§7) |
| `cdfe908c52` (2021) | A subtractive pipe with no base made a solid; now an error | `sweep_cut` needs a base, at the gate |
| `03a8ff7841` (2021) | A solid's face as a section | Not in the first sweep: the profile is a sketch's |
| `6d0c6b4119` (2021) | A point as a section | Not in the first sweep (a loft's point, docs/ports/loft.md) |
| `4ac7f57ac4` (2025) | The one-solid rule | As every sketch feature (M3.6, S5) |
| `a2c5788a98` (2025, #18003) | A subtractive pipe failed: names carried through sewing. It also split a closed path's solid into its shells, made each a solid turned outward, and fused them, so a hole's void becomes a solid fused away: 1.1.3 sweeps an annulus round a closed path as a solid torus (§2), a regression no later commit fixes (main at 4fc66f7b7, the weekly of 2026-12-09, the same; reported as FreeCAD #24996, a script and the cause drafted for it) | Silico sews nothing it names (§7, decision 7), and a hole's shell on a closed path stays a void: the tube |
| `94f4cb77f6` (1.1.3's pick of `4f3a74835e`, #23265) | "Fix both Pipes": names from the maker (`PSH`), and end faces that aren't planar made as B-spline or filled faces | Names from the maker, with both sources (§3); a planar profile's ends are planar |
| `01178dfd04` (1.1.3's pick of `73f848a3d5`) | The body's fuzzy value in the boolean | Silico's booleans already take FreeCAD 1.1.3's automatic value |
| `acdce56122`, `4a71de647d` (main, 2026) | The profile's face verified as a pad's; a common for subtractive features | Not 1.1.3's |

None of them checks the path's smoothness, the profile's place on the path, or the solid's crossing itself: §2's wrong results are 1.1.3's own.

## 5. FreeCAD's tests

| Test (1.1.3) | What | Port |
|---|---|---|
| `TestPipe.testSimpleAdditivePipeCase` | A circle r 1 on XY, swept along a line 1 up z on XZ: π | The oracle (S1), and the rebuild's first test |
| `TestPipe.testSimpleSubtractivePipeCase` | The same cut from a 10 × 10 × 1 pad: 100 − π | The oracle (S2) |
| `TestTopologicalNamingProblem.testPartDesignElementMapPipe` | A unit square swept along a unit line: volume 1, its box the unit cube, 26 names, 6/12/8 | The rebuild, on the real kernel's recorded history: every name of §3's table, and the counts |
| `…testPartDesignElementMapSubPipe` | The same cut from a 10 mm box: 999, 9/21/14, 44 names | The oracle, the box a sketched pad |
| `…testPD_TNPSketchPipeSketchMove` | `pass # TODO` | Silico's own: the path's sketch moved, the sweep's names kept (§3) |
| `TopoShapeExpansionTest.makeElementPipeShell` (Part, C++) | A vertex's rail named `Vertex1;:G;PSH;:H2:7,E` | The FreeCAD form's renderer, on the recorded history |
| `TopoShapeTest.testAppPartMakeSweepSurface` (Part, Python) | `makeSweepSurface` of an edge along a path | Not ported: a surface, not a solid |

## 6. SolidWorks and Fusion

docs/ux/solidworks.md (§5, *Sweep*) and docs/ux/fusion.md (*Sweep*) have them, each line with its source. What they settle here:

- **Behavior (SolidWorks):** a closed profile for a boss, open or closed paths, a path of sketched curves in one sketch, "The start point of the path must lie on the plane of the profile", and "Neither the section, the path, nor the resulting solid can be self-intersecting". Its orientations: *Follow Path* ("Section remains at same angle with respect to path at all times") and *Keep Normal Constant* ("Section remains parallel to the beginning section"); its twist options, guide curves, and *Bidirectional* are later fields.
- **The dialog (Fusion):** *Type* Single Path, *Profile*, *Path*, *Chain Selection*, *Distance*, *Taper Angle*, *Twist Angle*, *Orientation* (*Perpendicular* and *Parallel*), and *Operation*.

## 7. What Silico does

Proposed, for the maintainer (decisions below): the document shape changes the format, so it is his to approve, as every type has been.

### The path

A path is read from a sketch as a profile is (M3.5, `profile`), by a new reader beside it (`path`): every curve of the sketch that isn't construction, solved, as one chain:

- **One chain:** its curves joined end to end by the points they share, as the profile finds its loops, each point on at most two of them. Open, with two ends, or closed, a loop. A sketch with no curve, curves that don't meet (S16), a point where three meet (S20), or a chain that crosses itself (as the profile's crossing check finds it) is refused, naming the points and curves.
- **Tangent where it bends:** where two curves meet, their tangents agree to within 1e-6 rad (proposed: well above a solved tangency's residue, and far below OCCT's 1e-2 rad, `Angmin`, at which `MakePipeShell` starts treating a joint as a corner and applies its transition); a corner is refused, naming its point (decision 5). A sketch's fillet makes one.
- **Planar, by construction:** a sketch's curves are lines, arcs, and circles in its plane, so a path is too. Its plane's normal is the binormal every orientation of §2 agrees on (S13, S14).
- **Where it starts** (decision 3): an open path starts at an end that lies on the profile's plane, anywhere on it, as SolidWorks says, and leaves the plane there (its tangent not in the plane); the profile is swept keeping its offset from that start (S7c, S13, S14, and FreeCAD's TNP pipe tests, whose path starts at the square's corner). If both ends lie on the plane, the start is the one inside the profile's outer loop or on it; both or neither, refused as ambiguous. A closed path meets the profile's plane at exactly one point inside or on the outer loop, and crosses it there (its tangent not in the plane); none, two or more (a crossing and a touch both inside count two), or a touch with its tangent in the plane (a ring resting on the profile's plane, which would sweep the profile edge-on, or an S-bend's inflection lying in it), refused. A path that doesn't start (S7, S7b) is refused, saying how far each end lies from the plane. The kernel is given an open path's start as the spine's own first vertex (`Add(profile, location vertex)`: OCCT honours only a vertex `IsSame` one of the spine's, BRepFill_SectionPlacement.cxx:204–217, and searches for itself otherwise). A closed path's spine starts at one of its own points, a circle's vertex at angle 0 or a chain's point with the least ID (every joint has its section edges whichever is the seam, so the names don't hang on the choice), and OCCT places the profile, as FreeCAD does (S8c, the profile half a turn from the circle's vertex, the same solid as S8). OCCT's placement takes, for each of the profile's loops on its own (each loop is its own `MakePipeShell`), the crossing of the plane nearest that loop's centre (a circle's centre, or the inertia axis of points sampled on the loop: GeomFill_SectionPlacement.cxx:192–340, the pick :415–457), not the crossing inside the loop; where another crossing is nearer, it starts elsewhere. So the kernel asks beforehand, as `BRepFill_PipeShell::Place` does (BRepFill_PipeShell.cxx:983, :1190–1206): it builds the same location law from public classes (`BRepFill_Edge3DLaw` of the spine with the orientation's trihedron, `GeomFill_CorrectedFrenet` or `GeomFill_Fixed`; which crossing OCCT picks hangs on neither the trihedron nor the transition), calls `CurvilinearBounds(NbLaw())` on it first (the pipe measures its law so only for several sections, :1013; with one it calls `Place` unmeasured, :983, and never reads the abscissa), since on a fresh law, for a crossing past the spine's first curve, `AbscissaOnPath` adds the crossing's own edge's length (`BRepFill_LocationLaw::Abscissa`, BRepFill_LocationLaw.cxx:667–683: the port review's probe, 65.707963 for S8b's true 45.707963), puts each loop to `BRepFill_SectionPlacement` without contact or correction, and refuses, as data naming the loop, a placement whose abscissa isn't the core's crossing's, to 1e-7, modulo the closed path's length. On the crossing's curve OCCT weighs the curve's ends too: each end within 1e-5 of the profile's plane is a candidate (the start, then the end where strictly nearer), and each crossing on the curve replaces the candidate where it is strictly nearer the loop's centre (`IntTol`, GeomFill_SectionPlacement.cxx:375, :415–457). So a joint within 1e-5 of the plane is taken only where it is no farther from the loop's centre than the crossing is; a path square to the plane through the loop's centre is always placed at its crossing. The core picks by the same rule, the joint or the crossing, before it compares (the port and tests reviews' probes: M6.S2's snap cases, §8), centring each loop as OCCT does: the mean of ten points on each span of the loop made one B-spline, an arc's spans rational quadratics, and two lines' joint removed where `RemoveKnot` removes it, the B-spline of degree 1 until an arc is added and 2 from then on (where the knot is removed twice, its tests different), each model-space coordinate to 1e-7, the seam's never (`path::occt_centre`; M6.S3's port review's probes). OCCT also weighs the spine's own start, in its first pass over the whole wire, and at a knot takes the neighbouring curve's law where its angle is larger (BRepFill_SectionPlacement.cxx:162–194, :240–258); the core doesn't follow these, and where they move OCCT's pick the check refuses, naming the loop. The 1e-7 itself is unpinned by a test: the snap cases agree with OCCT to about 5e-10, and no case falls between. A check after the sweep can't see it: OCCT carries the loop into the trihedron's frame at the crossing it picked and back, so every profile vertex lies on its rail whichever crossing that was (the port and tests reviews' probes: a loop placed at either of an ellipse's two crossings has its vertices on their rails to 1e-14). M6.S2 tests it both ways.
- **Not too tight** (`follow`): for each arc of the path, the profile, carried along it, stays on the far side of the arc's axis (the line through its centre square to the path's plane): its reach toward that centre, measured in the profile's plane from the path along the line to the centre (not its reach in any direction: a profile reaching away from the centre is fine, 550π in §2), is at most the arc's radius. Touching the axis at a point is allowed where the profile is smooth there, as a revolve's profile may touch its axis (M3.6, S12b, a circle); a corner touching it is refused, since `MakePipeShell` throws on it ("gp_Dir() - input vector has zero norm", a diamond's corner, and FreeCAD 1.1.3 the same, M6.S1), so the refusal is a named `invalid_input`, not `kernel_failed` (Fable's ruling, 2026-12-12): a corner is a profile point where two curves meet with tangents differing by more than 1e-6 rad (the path's joint tolerance, above), and it touches the axis where it lies within the reach tolerance below of it (M6.S3 probed a shallow corner, 1e-3 rad, which OCCT throws on as on the diamond, and a half disc whose straight side meets its arc on the axis, which it builds invalid, so the rule stands unnarrowed); an edge lying along the axis is refused, since `MakePipeShell` doesn't build it (§2); past the axis is refused (decision 6). The core checks it on the solved numbers before the kernel is asked, exactly, since a path's curves are lines and arcs (to 1e-9 of the arc's radius, or of 1 mm if that's larger: never of the profile's distance from its sketch's origin, which would take a profile a millionth past the axis once the origin is a metre off, M6.S1's break-it), and names the arc, its radius, and the profile's reach. Along a `fixed` path the profile doesn't turn, and no arc rule applies; but a translated profile sweeps the same space again wherever the path turns back toward the profile's plane, so a `fixed` path never turns back: its unit direction's component along the profile's unit normal, taken the way the path leaves the plane, is never below −1e-9 (exact on lines and arcs: on each curve, the least of it is at an end or, on an arc, where the arc's direction is furthest from the normal), and no line of it runs along the plane (its component within ±1e-9 of 0), where the profile slides within its own plane and leaves a sheet of no thickness (S13 `fixed`, whose arc ends parallel to the plane, keeps the rule and is built; no arc can run along the plane, since the path lies in one plane and one parallel to the profile's never leaves it), and a closed path, which always turns back, is refused `fixed` (decision 4: in the stress test every closed `fixed` sweep folded back on itself, its volume none; §7, *The stress test's sweeps*). Two arcs meeting parallel to the plane and rising again (S13's arc and its mirror), which the rule takes, OCCT builds right: 640 by Cavalieri, its centre and box by hand (M6.S3). Both rules proposed by M6.S1 and taken by Fable (2026-12-12), the tolerances as `check-sweep-hand.py` has them.
- **The profile's sketch and the path's are two sketches** (SolidWorks'), neither of them the other.

### The kernel request

`Op::Sweep { faces, path, orientation, placement }` (M6.S2), as dumb as `Prism`: the profile's face (one face, from `MakeFaces`); the path (`SweepPath`: its sketch's plane and its curves, lines and arcs or one circle, in the sketch's coordinates, in their order from the start, each walked from its start to its end, each starting exactly where the one before ends); `Follow` or `Fixed`; and the distance along the path from its first point where the core finds the path crosses the profile's plane (decision 6), one for the face, since a face is one piece: each of its loops lies where the path crosses its plane inside the outer loop, so each is placed there (M6.S2's break-it: each loop's own pipe would carry a hole from wherever it was told; and its architecture review: a list whose only valid value is one number repeated, one number). The worker places the curves on the plane, builds the spine by `wire.h`, the one header `make_faces` and the stress harness build their wires by, gives an open path's first vertex to `Add`, and asks OCCT where it would place each loop (above) before anything is swept, the bridge reporting OCCT's abscissas and the path's length as facts, and the kernel's Rust deciding (`along.rs`, `placed_at`; M6.S2's architecture review: no decision in the shim): a loop placed elsewhere, by more than the length tolerance, 1e-7, round a closed path either way, is refused as data (`LoopMisplaced`: the loop, OCCT's abscissa, and the core's). Whether a loop is reversed, the path's direction against the face's normal at the outer loop's placement, is the call's own, read from OCCT's law: no field. It sweeps each of the face's wires along the spine with `MakePipeShell` set up as FreeCAD sets it (decision 7), faces the ends on the shells' end wires, and makes the solid, single-threaded, at FreeCAD's tolerance, and replies `Built` with OCCT's history as its makers give it (§3): the face as input 0, the path as input 1, its curves as edges and its points as vertices in order (each curve's start, and an open path's last end; a circle's one vertex), and an open path's start and end faces as the history's ends; the core pairs each element's sources from it and the result's topology (`History::paired_path_sweep`) and checks the pairs against §3's rule (`History::path_sweep_fault`; both, `History::checked_path_sweep`), and keeps the raw history, so the rebuild cache holds the worker's alone, keyed by its identity, and whatever names the sweep's elements pairs it again as the running core does (M6.S2's second review round: a pairing cached under the worker's key would outlive a change to the core's). Its refusals are data: the request's own check (`check_sweep`, the path's, and the placement, finite and not below 0) before OCCT, and a face that isn't one face, or is reversed or moved; OCCT's throw in its words (`Occt`); a loop misplaced; a sweep not done (`SweepNotDone`, the loop and OCCT's status by name); and Silico's checks of the result: invalid, inside out, or of no volume (`checked_result`). It doesn't run `BRepAlgoAPI_Check`'s self-interference test, which costs hundreds of times the sweep (decision 6, as amended): the core's exact rules stand in for it, and what they can't see, a path that comes back on itself (S23), is built as FreeCAD builds it, a known wrong result. The fake kernel gets a symbolic sweep (`fake.rs`, `AlongNumbers`): bytes that say what made it, every element numbered and reported as the kernel's worker reports it, OCCT's answers alone, which the core pairs into §3's both sources, with OCCT's positions, measured by Pappus's theorems along the path (`fixed`, by the path's rise), each loop placed where the core says, and the kernel's refusals but the placement's and OCCT's own.

### The `sweep` and `sweep_cut` types: **proposed, for the maintainer**

```json
{
  "id": "w0000001", "type": "sweep", "v": 1, "name": "Sweep", "base": "p0000001",
  "sketch": "s0000001",
  "path": "s0000002",
  "orientation": "follow"
}
```

- **`base`:** optional for `sweep` (a first solid, as a pad's), required for `sweep_cut` (a pocket's rule, M3.6), consumed as a pad's is.
- **`sketch`:** the profile, a sketch before this feature, one region, as a pad's (M3.5, M3.6: open, crossing, and several regions refused).
- **`path`:** a sketch before this feature, not `sketch`, read as above.
- **`orientation`:** `follow` (SolidWorks' *Follow Path*, Fusion's *Perpendicular*, FreeCAD's `Standard`) or `fixed` (SolidWorks' *Keep Normal Constant*, Fusion's *Parallel*, FreeCAD's `Fixed`). Every field is written but an optional `base`, which is left out when there's none, never `null` (D6, M3.6).
- **No twist, scaling, taper, guide curves, sections, or bidirectional:** later fields, each added without renaming anything.

**The gate's refusals** (`invalid_input`, from the text alone, every one at once):

| Refusal | Parameter |
|---|---|
| `sketch` or `path` not a sketch before this feature | `sketch`, `path` |
| `path` the same sketch as `sketch` | `path` |
| A path sketch with no curve but construction | `path` |
| A path whose curves, by the points they share, aren't one chain: a point on three curves, or curves in two pieces | `path`, with the points |
| `orientation` not one of its words | `orientation` |
| `sweep_cut` with no `base`; a `base` that isn't a feature with a solid before this one, or one another feature consumes | `base` |

```json
{"code": "invalid_input", "message": "sweep w0000001's path, s0000002, branches at point 4f2kq9xa, where three curves meet: a path is one chain of curves", "feature": "w0000001", "elements": ["s0000002.sketch.Vertex.4f2kq9xa"], "elements_total": 1, "parameter": "path", "cause": null, "suggestion": "remove or make construction the curves that aren't the path, so one chain is left", "candidates": [], "ranking": [], "advice": null}
```

**The rebuild's refusals:**

| Refusal | Code | Parameter | Elements |
|---|---|---|---|
| The profile's (open, crossing, several regions), as a pad's | as M3.5's and M3.6's | `sketch` | the profile's curves |
| The path crosses itself | `invalid_input` | `path` | the crossing curves |
| A corner in the path | `invalid_input` | `path` | the point, and its angle in the message |
| No end of the path on the profile's plane, both ends equally fit to start, or the path lying in the plane where it starts | `invalid_input` | `path` | the path's ends |
| A closed path that crosses the profile's plane at no point inside or on its outer loop, or at two or more, or touches the plane there with its tangent in it | `invalid_input` | `path` | the points where it meets the plane (none if it never does) |
| OCCT would place a loop of the profile at another crossing of the path than the core's (`BRepFill_SectionPlacement` asked before the sweep) | `kernel_failed` | `path` | none; the loop in the message |
| Too tight: the profile reaches past an arc's axis, or touches it at a corner or along an edge | `invalid_input` | `path` | the arc, its radius and the reach (or the corner, or the edge) in the message; the elements the arc, and the profile's corner's point or its line on the axis |
| OCCT threw, or the sweep isn't done | `kernel_failed` | none | none |
| A `fixed` path that turns back toward the profile's plane, runs along it, or is closed | `invalid_input` | `orientation` | the point where its direction is furthest from the normal, the line along the plane, or none for a closed path |
| The result invalid, or inside out | `invalid_result` | none | none |
| More than one solid, or nothing changed | as M3.6's S5 and S7 | | |

```json
{"code": "invalid_input", "message": "sweep w0000001 can't follow arc 7c1d0e2f of its path: the arc's radius is 3 mm, and the profile reaches 5 mm toward its centre, so the solid would cross itself", "feature": "w0000001", "elements": ["s0000002.sketch.Edge.7c1d0e2f"], "elements_total": 1, "parameter": "path", "cause": null, "suggestion": "make the arc's radius more than 5 mm, or the profile smaller on that side", "candidates": [], "ranking": [], "advice": null}
```

```json
{"code": "invalid_input", "message": "sweep w0000001's path has a corner at point 9b0c3d4e (the curves meet at 90°): a sweep follows a smooth path", "feature": "w0000001", "elements": ["s0000002.sketch.Vertex.9b0c3d4e"], "elements_total": 1, "parameter": "path", "cause": null, "suggestion": "round the corner with a sketch fillet, so the path turns along an arc", "candidates": [], "ranking": [], "advice": null}
```

```json
{"code": "invalid_input", "message": "sweep w0000001's path doesn't start at its profile: neither end of s0000002 lies on the profile's plane (they lie 5 mm and 25 mm from it)", "feature": "w0000001", "elements": [], "elements_total": 0, "parameter": "path", "cause": null, "suggestion": "move the path so one end lies on the profile's plane (a coincidence with the profile's centre, say)", "candidates": [], "ranking": [], "advice": null}
```

No refusal is the solid's overlapping itself: a path that comes back on itself (S23) is built as FreeCAD builds it, valid, its overlap counted twice, a known wrong result (decision 6, as amended).

The messages are drafts; the codes, parameters, and elements are the design.

**Names:** §3. The step's key holds the profile's and the path's solved geometry and `orientation`, as a pad's holds its sketch's and its extent.

**Patterns, timeline, suppression:** `copies.features` takes a sweep and a sweep cut, as it takes a pad and a pocket (N10's "a sweep's word" grows by the two, which is a grammar change of the step's scheme). A sweep is a child of both its sketches, as a pad of its one.

### The stress test

Before M6.S1 the stress test built two kinds of sweep, and neither was the call a sweep feature makes:

- **Kind 9** (55 cases in the reference): `BRepOffsetAPI_MakePipe` of a circle's face along a five-point B-spline. All 55 are done, none invalid, and their bytes the reference's on both platforms; but two are **inside out, with negative volumes** (cases 9 and 339, −3.98646 and −1.84067), valid to BRepCheck. OCCT's sweeps can turn a solid inside out without saying so, so a sweep's result needs the volume's sign checked, as `checked_result` does.
- **Kind 8**, the loft's (docs/ports/loft.md).

`BRepOffsetAPI_MakePipeShell`, its transitions, and its modes had never run in it, so the stress test came first (as helix's row has it): M6.S1's sweeps, below.

### The stress test's sweeps (M6.S1)

M6.S1 appended 131 sweeps to the stress test, after the helices, swept by the kernel's own recipe (`crates/silico-kernel/cpp/sweep.h`, which the kernel's `Op::Sweep` includes; the profile's face built as `make_faces` builds it, by `wire.h`, the one builder both share since M6.S2): the 23 rows of §2 that a smooth path can make, by name, 8 probes at the edges of the core's rules, and 100 randomized ones (tests/determinism/README.md has what they cover). `check-sweep-hand.py` works each one's volume out from its geometry alone, and applies the core's rules, which must refuse exactly the randomized sweeps it lists and the probes the note refuses. **Every entry is byte-identical across ten runs on Linux x86 and on macOS ARM, and the same on both.**

**The recipe,** probed before it was written: a `MakePipeShell`'s walls face outward exactly when its loop runs counter-clockwise about the path's direction where the loop is placed, inside out otherwise, in either orientation, and BRepCheck calls both valid. So the kernel reverses the loops when the path leaves the profile's plane against its normal (the path's direction read from the location law at OCCT's placement), faces the ends on the makers' first and last wires, each turned to meet the walls as `BRepFill_PipeShell::MakeSolid` turns its own, and turns nothing after: a solid that comes out inside out is refused.

**The verdicts:**

| Sweeps | What the core's rules say | OCCT's result |
|---|---|---|
| 80 clean: 40 open `follow`, 20 open `fixed`, 20 closed `follow` | taken | each valid, its volume by hand to 3.6e-11 at worst, a wall for each profile edge and path curve (each paired with one of each by `Generated`), and each loop on a closed path placed at the crossing nearest its centroid, to 1e-7 |
| 10 with an arc drawn tighter than the profile's farthest point | 4 taken, 6 refused (past an arc's axis) | the 4 valid, their volumes by hand; the 6 built valid and wrong |
| 10 closed `fixed` | refused (decision 4) | none with a volume: 4 inside out, 5 invalid, 1 valid of volume 0 |
| 23 probes | §2's verdicts: S12 and S12c refused past the axis, the edge on the axis refused, S8 `fixed` refused | 18 built at the note's volumes, S23 built as FreeCAD builds it (4π(29 + 15π), the known wrong result), S12 valid and wrong (+370.110165), S12c invalid, the edge on the axis not done (`PipeNotDone`), S8 `fixed` of volume none |
| 8 probes at the rules' edges | refused: S12b's disc a millionth past the axis (S12b, touching it, built, and S12b's disc as two half circles joined smoothly on the axis, built, 13.5π²), and a diamond touching the axis at a corner; `fixed` arcs from the plane turning back by a half turn, just past a quarter turn (heading down by a millionth at the end; S13 `fixed`, ending parallel, built), and past three quarters (down through the plane and climbing again at the end, so only its middle turns back); S5's path `fixed`, its last line along the plane (S13's arc stopped a millionth short of parallel and a line along its tangent, built, its volume by hand) | each but the diamond valid or inside out, and wrong: past the axis overlapping itself; the half turn of volume none (4e-13 here, 8e-12 in FreeCAD 1.1.3); the arc just past a quarter its fold counted out (4π times its end's rise, not its highest); past three quarters inside out (−100.530965); S5 `fixed` the area times the rise (160π), its last stretch a sheet of no thickness, as FreeCAD 1.1.3 builds it; the diamond thrown ("gp_Dir() - input vector has zero norm"), as FreeCAD 1.1.3 throws |

**The self-interference check, measured** on the CI VM over the 122 sweeps built of the first 123 (before the 8 probes at the rules' edges), by `BOPAlgo_CheckerSI` at each level (`BRepAlgoAPI_Check` runs level 5): the builds take a few milliseconds at most and 0.16 s in all; level 5 takes 47.6 s in all, and 9.06 s for one clean sweep of 72 faces that builds in 0.7 ms. It flags 19: the 10 closed `fixed` sweeps and S8 `fixed`, 5 of the 6 the arc rule refuses, S12, S12c, and S23. The cheaper levels miss what it finds: edges against edges (level 2, 48 ms at worst) miss 14 of the 19, the folds and the too-tight random arcs; edges against faces (level 4, 2.69 s at worst) miss 3. So it is out of rebuilds and the stress run (decision 6, as amended), and the probe programs keep it as the referee for the core's rules. Against it, the core's rules refuse everything it flags but S23, and one sweep more: sweep064, a slot reaching 0.46 mm past a 34° arc's axis, which OCCT builds valid and the check passes, but whose wedge past the axis is swept inside out, so its volume (11.502188) subtracts that wedge where the solid should add it.

### Protected files the steps touch

- `tests/determinism/stress.cpp`'s reference, `tests/determinism/stress-reference.json`, the sweep's new kind, by addition.
- `crates/silico-core/tests/contract/document-schema.json`: the two types, the `SweepOrientation` enum, and `NamingScheme`'s new scheme; `commands/add_feature.json` and `commands/remove_feature.json`; `crates/silico-mcp/tests/contract/tools.json`.
- A new `naming-scheme-N.silico` (a sweep along a line, an arc, and a line; a sweep cut; a closed path; a fillet on a wall's edge by its two-source name), and the earlier schemes' files as they are; `commands/examples/version/result.json` and `replace_text/refused-no-naming.json`, their scheme; the `tests/golden/*.silico` documents' `naming` line.
- A new `tests/oracle/sweeps.silico` (TestPipe's two cases, the TNP pipe cases as sketched pads, and §2's built rows), and `tests/determinism/oracle-reference.json`'s entries for them, by addition. The harness learns PartDesign Pipe, `Mode` `Standard` or `Fixed`, `Transition` irrelevant on a smooth path.

## 8. Proposed steps

For docs/roadmap/m6-features.md, after draft's (a later pull request merges every feature's rows into the plan). "M6.S" numbers them in this note only.

| Step | Needs | Builds | Done when |
|---|---|---|---|
| M6.S1 Sweeps in the stress test | This note | **The stress test** gains a kind for `MakePipeShell` (decision 7) of a profile with and without a hole along a path of lines and tangent arcs, open and closed, each orientation; its reference grows by the kind's entries alone, with the maintainer's OK (protected) | **Both platforms** give the reference's bytes for every entry, ten runs; **the kind's verdicts** are recorded in this note (how many done, invalid, or inside out) |
| M6.S2 The sweep in the kernel | M6.S1 | **The request:** `Op::Sweep`, the profile's face along a spine of lines and arcs, or one circle, `Follow` or `Fixed`, single-threaded. **Its history:** OCCT's answers alone, and the ends from `FirstShape` and `LastShape`; the core pairs each wall face, rail, section edge, and vertex with both its sources (§3; moved from the kernel in M6.S2's review, ARCHITECTURE.md's invariant 2). **Its refusals as data:** OCCT's throw, not done, invalid, inside out, and no volume; no self-interference check (decision 6, as amended). The fake kernel's symbolic sweep. **The request's own check,** before OCCT, as `sweep.h`'s `make_path` and `sweep` refuse already (M6.S1's break-it): no curve; a circle with other curves; a curve not starting where the one before ends (OCCT sweeps up to it, drops the rest, and calls the solid valid); a radius not finite or not past the length tolerance (a whole circle of radius 0 crashes OCCT's `BRepFill_LocationLaw::TransformInG0Law`); an arc's range not in (0, 2π); an arc's ends not where its radius and range put them, to 1e-7 mm, as the profile's check has it (`off_circle`: OCCT builds such a path invalid, or as the last curve ignores its end); a face reversed, moved, or with an empty loop (the face's own orientation and location; a loop reversed or moved inside a face, which `make_faces` never builds and the core sends only `make_faces`'s, is unchecked, M6.S2's port review). **Shared builders:** `make_path` and `make_faces` build their wires by one header's code, and the stress harness's profile by it too (M6.S1's review). **The loops' reversal** (the sign of the path's direction against the profile's normal at the placement, which `sweep.h` reads from OCCT's law in M6.S1): settled as the call's (M6.S2): `sweep.h` reads it from OCCT's law at the outer loop's placement, and the request has no field for it | **Hand values,** on the kernel: §2's S1 to S5, S7c, S8 to S11, S13, and S14 (π; 200π; 40π²; 4π(50 + 5π); 80π; 160π²; 4π(80 + 20π); 40π; 80π; 30π; 120π and, fixed, 320; 80π/3), each valid, its volume, area, and centre of mass worked by hand to 1e-7 of their values, its tight bounding box by hand, and §2's counts (so a profile placed or turned wrongly, which keeps the volume, fails). **Refused as data:** S12c (invalid), the edge on an arc's axis (not done), and S8 swept `fixed` (no volume). **Built wrong, as OCCT builds them:** S12 (valid, +370.110165, the core's to refuse first, M6.S3) and S23 (valid, 4π(29 + 15π), its overlap counted twice, a known wrong result). **History:** every entry of a square along line, arc, line by hand (12 wall faces from 4 edges × 3 curves, each with both sources; the start and end rims one source each, never the path's ends). (S8's and S8b's names, written out exactly, moved to M6.S4, whose naming scheme first names a sweep's elements.) The placement check both ways: S8 with an annulus r 2 and r 1, every loop placed where it lies, built, 120π² = 1,184.352528 by Pappus, its centre of mass and box by hand; S8b (its crossing on the third curve from the spine's start) and a closed chain with the profile at (−20, 0, 0) on its third curve, each built, the check's abscissa the true one (45.707963 = 20 + 5π + 10 for S8b); a closed path with a second crossing nearer a hole's centre than the inside crossing refused, naming the hole; and a stadium of lines and arcs crossing a thin 40 × 2 rectangle inside at (18, 0, 0) and again outside at (0, 3, 0), nearer its centre, refused, naming the outer loop (OCCT would build 5,938.387067 from the outside crossing, the port review's probe); and the joint's snap, a 40 × 40 rounded rectangle on XZ with corners r 10, its joint at (20, 0, 10) at abscissa 20 + 5π, a circle r 2 on a plane 5e-6 from the joint: square to the path and centred on its crossing above the joint, placed at the crossing (35.707968268), and centred on its crossing below it, on the arc, at that crossing (35.707958268); the plane turned 30° about y, the centre 1 past the joint's foot, at the joint (35.707963268), and the centre 1 to the crossing's side, at the crossing (35.707969041); the plane turned so, 5e-6 below the joint, the centre past the joint's foot, at the joint, the arc's end (35.707963268), and on the crossing's side, at the crossing (35.707957494); and the turned plane 9.9e-6 above the joint, the centre past its foot, at the joint (35.707963268), and 1.2e-5 above, at the crossing (35.707977124) (the tests reviews' probes), and 0.999e-5 above, at the joint, and 1.001e-5 above, at the crossing (35.707974827), each built placed where these say, and refused placed elsewhere with OCCT's abscissa equal to these to 1e-9 (the core's pick equal to them to 1e-9 is M6.S3's, its reader's: so neither a joint always taken, nor never, nor the start alone weighed, nor a band off 1e-5 by more than 1e-8, nor one measured along the path, passes); each refusal the placement check's, its message naming the loop, before any sweep, so no check of the result can stand in for it. **Determinism:** two workers and the pool give the same bytes |
| M6.S3 The path | M6.S2 | **The reader** (`profile::chain`, the chain; `path::place`, its start and rules): one chain from a sketch's curves, open or closed, in order from its start; its refusals: no curve, two pieces, a branch, a crossing, a corner, a start off the profile or in its plane, an arc too tight (exact on lines and arcs) | **Each refusal** names its points or curves, on sketches by hand: S16's two lines, S20's T, a figure eight, a 90° corner and a 1e-3° one refused, a tangent joint built; joints 5e-7 rad off tangent built and 2e-6 rad refused; S7 and S7b refused with their distances, S7c and S13 built (both ends on the plane: one inside, built; both inside, refused; both outside, refused; an end exactly on the outer loop, built; each built case with its volume, centre of mass, and tight bounding box by hand, so the start it took is checked, and with its path drawn both ways, so the lower-ID end alternates: among them a 2 × 2 square at the origin and a major arc over XZ to (10, 0, 0), which builds from either end but is right only from the origin); a closed path meeting the plane inside the loop at no point, and at two, each refused; a ring r 20 on XZ resting on the profile's plane at the origin (its tangent in the plane) refused; a path crossing once inside the loop and touching the plane at another point inside it refused; a closed path of tangent arcs whose inflection lies at the profile's centre with its tangent in the plane refused; a closed path with a line lying along the plane inside the loop refused; S8c built, the same solid as S8; S12's arc refused naming its radius 3 and reach 5, S12c's reach 11, the stress test's sweep064 (a slot reaching 0.46 mm past a 34° arc's axis, which OCCT builds valid and the self-interference check passes, its past-the-axis wedge swept inside out) refused, S12b's touching at a point built (13.5π²), and again as two half circles joined on the axis, a diamond touching it at a corner refused, naming the corner, and a profile corner of 1e-3 rad touching it and an arc meeting a line at a corner on it, each refused, since OCCT throws on the first and builds the second invalid (Fable's ruling), an edge along the axis refused, the square reaching away from the centre built (550π), and S14's second arc, curving the other way, checked on its own side; a closed path started anywhere on its loop gives the same solid; a `fixed` path that turns back toward the profile's plane refused, naming the curve, since the turn can begin mid-arc, where the sketch has no point (a half turn, an arc just past a quarter turn, and one past three quarters, turning back only in its middle), one that never does built (S13 `fixed`, its arc ending parallel to the plane, 320), two arcs meeting parallel to the plane and rising again (S13's arc and its mirror) built at 640, as OCCT builds it, a line along the plane after an arc refused, naming the line (S5's path `fixed`), and S8 swept `fixed` refused; and M6.S2's placement cases, its joint's snap among them, each loop's placement as the reader works it out equal to OCCT's to 1e-9 |
| M6.S4 The sweep feature | M6.S3; the scheme before it on main | **The types:** `sweep` and `sweep_cut`, as §7 designs them and the maintainer approves (a schema change). **The gate's** and **the rebuild's refusals** of §7. **Names** (§3), and the naming scheme that adds the two words. **Patterns:** `copies.features` takes them. **The oracle:** `tests/oracle/sweeps.silico`, and the harness learns PartDesign Pipe | **FreeCAD:** TestPipe's two cases and the TNP pipe cases match, and every built row of §2 but S8 with an annulus, where FreeCAD fills the hole (§2), checked by hand instead (120π²); so too any sweep or sweep cut of a holed profile round a closed path, which FreeCAD fuses into one solid before it adds or cuts (a cut removing the whole torus, where Silico's leaves the ring inside the hole). **Through the document:** a tube (S11's annulus) along a line, an arc, and a line, its volume 3π(50 + 5π); a sweep cut through a pad; a fillet on a wall's edge surviving a change of the path's last length, and of its arc's radius, a line inserted in the path before the arc, and a sketch fillet added at a joint (the fillet staying on the same edge, checked by the solid's volume by hand); a fillet on the end rim following the end when a tangent line is added there; the naming scheme's proof file, its names exact; S8's and S8b's names written out exactly, the seam's section edges and vertices among them (S8's at `Vertex(U …Edge.<circle>)`), and S8b again with its points' IDs permuted so the least-ID point is another joint, every name the same (from M6.S2); every gate and rebuild refusal with its code, parameter, and elements. **Determinism:** each rebuild twice, byte for byte |
| M6.S5 The sweep dialog | M6.S4, the prototype's Sweep approved | **Fusion's Sweep**, Single Path: *Profile*, *Path*, *Orientation*, and *Operation* (join or cut) | **OK** writes what the typed `add_feature` would; a path refused is refused in the dialog, naming its point; **Cancel** restores the text byte for byte |

## Decisions

Each has a recommendation, for the maintainer, or for Fable under his standing brief.

1. **The type words.** Silico's code and naming design already say "sweep" for pad, pocket, revolve, and groove together (`SweepFeature`, `sweep.rs`, N9's "a sweep's profile", N10's "a sweep's word").
   - Options:
     - (a) `sweep` and `sweep_cut`, SolidWorks' Sweep and Swept Cut, Fusion's Sweep; the code's family is renamed in the step (`SketchFeature`, as the docs already call pad, pocket, revolve, and groove "sketch features").
     - (b) `pipe` and `pipe_cut`, FreeCAD's words, leaving the code's "sweep" alone.
     - (c) One type, `sweep`, with an `operation` field, as Fusion's dialog has it.
   - **Recommended: (a).** The words users and agents know are SolidWorks' and Fusion's, and a pad's pair is two types (`pad`, `pocket`), so a sweep's is too; the clash is in the code's names, not the format, and the rename is mechanical. (b) reads as a tube; (c) breaks the pad and pocket pattern every other feature follows.
2. **The path's source.**
   - Options:
     - (a) A sketch, every curve of it that isn't construction, one chain.
     - (b) A sketch's chosen curves (FreeCAD's sub-elements).
     - (c) Model edges besides (SolidWorks', FreeCAD's).
   - **Recommended: (a) now.** It's SolidWorks' "a set of sketched curves contained in one sketch", and it needs no reference into a sketch's elements, which the document doesn't have yet. Construction geometry keeps helpers out of the path. (c) needs edges by stable name and a 3D spine, after the 3D sketch Silico hasn't got.
3. **Where the path starts.**
   - Options:
     - (a) An open path's start is the end on the profile's plane, inside or on its outer loop; a closed path meets the plane there. Any other placement refused.
     - (b) SolidWorks' rule as written: an open path starts at an end on the profile's plane, anywhere on it, the profile swept keeping its offset from the path; where both ends lie on the plane, the one inside or on the outer loop; a closed path meets the plane at one point inside or on the loop.
     - (c) FreeCAD's: anywhere; OCCT finds the nearest point and sweeps the whole path both ways (S7), carrying the profile's offset from the path (S7b, S7c).
   - **Recommended: (b).** It's SolidWorks' behavior, it builds what FreeCAD's tests and the orientation probes build (S13 and S14, whose profiles sit beside their paths; the TNP pipe tests, whose path starts at the square's corner), and it refuses (c)'s surprises: a path crossing the plane mid-way (S7) and a path off the plane (S7b), whose solids aren't where the path is. (a) would refuse S13, S14, and S7c, sweeps whose offset is the point (a rail beside a channel). A U-shaped path from a face back to it (a handle) has one end inside the profile and one outside, so (b) finds its start; both inside, or both outside, are refused as ambiguous. The kernel is told the start rather than left to find it, since OCCT's placement takes the nearest point, which for a U is either end.
4. **Orientations.**
   - Options:
     - (a) `follow` and `fixed`.
     - (b) `follow` alone.
     - (c) FreeCAD's five.
   - **Recommended: (a).** On a planar path of lines and arcs, `Standard`, `Frenet`, and the plane's normal as binormal give the same solid (S13, S14, no flip at an inflection), so one word covers them, and the kernel builds it by whichever mode the stress test proves; `fixed` is SolidWorks' *Keep Normal Constant* and Fusion's *Parallel*, and is exact by Cavalieri (S13, 320). `Auxiliary` and a chosen binormal need a 3D path to differ. `fixed` along a closed path always folds back on itself (M6.S1: every one in the stress test, inside out, invalid, or of no volume), so it is refused there, the word kept; and along an open path that turns back toward the profile's plane (§7, *Not too tight*).
5. **Corners.**
   - Options:
     - (a) Refuse a corner, naming its point, with the advice to fillet it in the sketch, as the plan drafted.
     - (b) Mitre it: OCCT's `RightCorner`, FreeCAD's *Right corner*.
     - (c) Round it: `RoundCorner`.
     - (d) FreeCAD's default, `Transformed`.
   - **Recommended: (a) now, (b) as a later step.** (d) is never right: valid and wrong (S6, 120π for 200π; S6c, 480 for 800). (b) was exact in every probe (90° and 120° corners, a square profile, a closed square path) and is what SolidWorks builds for frames; but every probe's corner joined two lines, and a corner beside an arc, or one turned past 90° with a wide profile, is untested and can cross itself. Since corners need no field (a later Silico would build what this one refuses), (b) can come later with its own probes without changing the format.
6. **A solid that crosses itself.**
   - Options:
     - (a) The core's exact rule on the arcs before the kernel (§7, *Not too tight*), and the kernel's self-interference check on the result for what the rule can't see (a path that comes back on itself, S23).
     - (b) The kernel's check alone.
     - (c) Neither: build what OCCT builds, as FreeCAD does.
   - **Recommended: (a),** as first taken, and amended below. (c) hands on an inside-out solid (S12), an invalid one (S12c), and a valid one whose volume counts its overlap twice (S23). The core's rule names the arc and says by how much, which the kernel's check can't. The rule's equality, a profile touching the arc's axis at a point (S12b, which OCCT builds valid with a degenerate apex, 13.5π²), is built, as a revolve's profile may touch its axis (M3.6): the arc's part of the sweep is a revolve about that axis, so one rule serves both. An edge lying along the axis is refused, since `MakePipeShell` isn't done with it (§2), though a revolve builds one.
   - **Amended (Fable for the maintainer, 2026-12-12):** the self-interference check comes out of rebuilds and the stress run, since it costs hundreds of times the build (M6.S1 measured it, §7, *The stress test's sweeps*; the loft's agent found 1 to 11 s against 0.05 s). It stays in the probe programs as the referee for the core's rules, its verdicts recorded here. Rebuilds keep BRepCheck, the inside-out and no-volume refusals, the core's exact rules (the not-too-tight rule among them, for S12 and S12c), and the placement check. S23's overlap is built as FreeCAD builds it, a known wrong result.
7. **The kernel call.**
   - Options:
     - (a) `BRepOffsetAPI_MakePipe` of the profile's face: one call, caps and holes made by OCCT, in the stress test already (kind 9).
     - (b) FreeCAD's: one `MakePipeShell` per wire, the ends faced from `Simulate`, sewn, solidified, and turned outward.
   - **Recommended: (b),** `MakePipeShell`, the probes decide it (§2, *Silico's OCCT*): `MakePipe`'s fixed mode gives 120π where FreeCAD's `Fixed` gives 320, and it has no corners for decision 5's later mitre; `MakePipeShell` matched FreeCAD in every case. The kernel need not sew: each wire's shell ends on the wires `FirstShape` and `LastShape` give, so the end faces are made on those wires (the outer and its holes as one face), sharing their edges, and the solid assembled from the faces, as `MakeSolid` does for one wire; no step renames through sewing (#18003, #23265), and no orientation is guessed: an inside-out result is refused (`checked_result`).
8. **The naming scheme.** `sweep` and `sweep_cut` are new type words, and the two-source wall names are a new shape of history, which a reader of the scheme before refuses.
   - Options:
     - (a) A scheme of its own, a strict superset of the one before (draft's, if it lands first), as shell's 7 and hole's 8 were.
     - (b) One scheme for sweep and loft together, if they land in one milestone.
   - **Recommended: (a),** as every feature has taken one: a scheme names the words it reads, and the oracle and golden files move one scheme at a time.
