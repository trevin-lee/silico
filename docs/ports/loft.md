# Loft

The port note for loft (docs/roadmap/m6-features.md, place 6, after sweep), written before its steps as CLAUDE.md's *Port behavior, not lines* and the plan's *Study* require. FreeCAD calls it Loft (`AdditiveLoft`, `SubtractiveLoft`), SolidWorks Lofted Boss/Base and Lofted Cut, Fusion Loft. It shares docs/ports/sweep.md's end faces, its cut, its self-overlap check, and its naming questions, which that note sets out; this one refers to them.

## Sources

- **FreeCAD 1.1.3** (tag `1.1.3`, `145529fe74`): `src/Mod/PartDesign/App/FeatureLoft.cpp` (418 lines; "FL:n" below is its line n), `src/Mod/Part/App/TopoShapeExpansion.cpp` (`makeElementLoft`, `prepareProfiles`, `MapperThruSections`; "TSE:n"), and their tests (§5). Main (`876271d660` and later) only where it moved on, chiefly `fceab772d2` (issue #6130).
- **OCCT 7.9.3** with Silico's patches: `BRepOffsetAPI_ThruSections`, `BRepFill_CompatibleWires`, `BRepFill_Generator`.
- **Probes,** on the CI VM, x86-64 Linux, 2026-12-12, by the programs docs/ports/sweep.md names and `matchprobe` (decision 3's matching on Silico's OCCT, its source in this note's pull request beside theirs): FreeCAD 1.1.3's PartDesign Loft headless (`fcprobe.py`, `fcprobe2.py`), its sketches attached to the body's origin planes, offset along their normals by `AttachmentOffset`; and `sweepprobe` on Silico's OCCT, each case 50 times in each of three processes.
- **The stress test's** kind 8 (§7, *The stress test*).
- **SolidWorks' Loft and Fusion's Loft,** from their published help, in docs/ux/solidworks.md (§5, *Loft*) and docs/ux/fusion.md (*Loft*), with their reference and offset planes.

## 1. What FreeCAD 1.1.3 does

### `PartDesign::Loft` (FeatureLoft.cpp)

`AdditiveLoft` and `SubtractiveLoft` are one class, `Loft`, a `ProfileBased` feature: its `Profile` is the first section, and of its own it has `Sections` (the rest, each a feature and its sub-elements), `Ruled` ("Create ruled surface", false), and `Closed` ("Close Last to First Profile", false) (FL:42–48).

- **Each section's shape** (`getSectionShape`, FL:66–153): a sketch whole, even when one of its elements is picked, unless that element is a vertex (#16630, `256ad7a01a`); otherwise the picked sub-elements. Its wires, and its free edges made into wires (`makeElementWires`), **in the order the sketch's shape lists them**: its curves' creation order. With no wire, its vertices. A section with another count of wires or vertices than the profile's: "Sections need to have the same amount of wires or vertices as the base section".
- **`execute`** (FL:155–418):
  1. At least one section ("Loft: At least one section is needed").
  2. **Wire sections paired by index** (FL:195–209): the profile's i-th wire with each section's i-th wire. An annulus drawn outer circle first and a section drawn inner first pairs the outer with the inner (issue #6130; §2, L9b). Main sorts each section's wires by nesting depth first (`fceab772d2`, 2026-09), which 1.1.3 hasn't.
  3. **`Closed` is ignored with fewer than three profiles** (FL:211–214, `0c59bfc718`).
  4. **One shell per wire index** (FL:218–231), `makeElementLoft(wires, notSolid, ruled, closed)`.
  5. **The ends:** the first is the profile's own face (`getTopoShapeVerifiedFace`), the last made from each wire index's last wire by `FaceMakerBullseye`, then `FaceMakerCheese`, then `FaceMakerSimple`, the first that works (`9a5d934eab`, #19183: Bullseye needs coplanar wires); a vertex has no face. The shells and ends are sewn at 1e-7 ("Loft: Failed to create shell"), each shell made a solid and **turned outward** if the classifier finds infinity inside, several fused (FL:235–330).
  6. **The boolean:** with no base, the one-solid rule and the solid itself, **for a subtractive loft too**: 1.1.3 returns the tool as a positive solid (§2, L13). `7803740edd` (2021) had made that an error, and `ecf7e51ab3` (2024-05-20), removing the code behind `FC_USE_TNP_FIX`, removed it. With a base, a fuse or a cut with the body's fuzzy value, refine, and the one-solid rule (FL:336–378).

### `TopoShape::makeElementLoft` (TopoShapeExpansion.cpp)

`BRepOffsetAPI_ThruSections(isSolid, ruled)` with `SetMaxDegree(5)` (TSE:4353–4440):

- **`prepareProfiles`** (TSE:2374–2403): a face becomes its wires; loose edges a wire; each profile one wire or one vertex ("Profile shape is not a single vertex, edge, wire nor face.").
- Two profiles at least ("Need at least two vertices, edges or wires to create loft face").
- **Consecutive profiles whose centres of gravity coincide** (to 1e-7) are refused: "Segments of a Loft/Pad do not have sufficient separation" (`9ee2c74545`, 2024, #5855: such sections crashed or froze OCCT; §2, L11). It's the only check of where the sections lie, and it compares centres, not planes: two sections on one plane with different centres pass it, and two squares centred alike on XY and XZ don't (L11b). The centre is each wire's own (`getCenterOfGravity` of the wire: its edges' length-weighted centre, not its face's area centre), compared for each wire index's loft, holes included (FL:220–224).
- **Closed** adds the first profile again as the last, unless the last is a vertex ("can't close Loft with Vertex as last profile. 'Closed' ignored.").
- **`CheckCompatibility(true)`:** OCCT's `BRepFill_CompatibleWires` matches the wires before the surfaces are built (below).
- **Names:** `MapperThruSections`, from `GeneratedFace` and the first and last profile's `FirstShape` and `LastShape`, op code `LFT`.

### OCCT's `BRepOffsetAPI_ThruSections` (7.9.3)

- **Ruled or smoothed:** ruled builds a ruled surface between each pair of consecutive sections' matched edges; smoothed approximates one B-spline surface through every section's matched edge, to `SetMaxDegree` (FreeCAD's 5) and a 3D precision of 1e-6. With two sections the two are the same solid, byte for byte (§2).
- **Matching** (`CheckCompatibility`, on by default; `BRepFill_CompatibleWires::Perform`): every section open, or every one closed, else `NotSameTopology`. For closed wires, when the edge counts differ or every wire is smooth (a circle), `SameNumberByPolarMethod`: each wire is cut where rays from its centre through the other wires' vertices meet it, so all have the same number of edges, matched vertex to vertex by angle. It doesn't always cut: where a ray lands within 10% of the hit edge's parameter range (as cut so far) of an end vertex not yet matched, it takes that vertex instead (`EdgeIntersectOnWire`, BRepFill_CompatibleWires.cxx:548–575; `myPercent` 0.1, :739, which neither ThruSections nor FreeCAD sets), taking vertices in each wire's order, so its columns, its topology, and whether it is done at all depend on where each walk starts (§2). Otherwise `ComputeOrigin` (BRepFill_CompatibleWires.cxx:1646), which takes each later wire's start and direction (every start, both ways) with the least sum of distances from the wire before's vertices, after moving it by its centre's offset in the first wire's plane. **The first section's start and direction are taken as they come.** In L1 that offset makes the two candidates tie exactly (each sums 2√1.25 + 2√4.25 ≈ 6.36: the profile's near side to the section's near side, or to its far side), so which one OCCT keeps is decided by rounding and by which it tries first, and FreeCAD's 1 or 0.5 by the first sketch's walk (§2, L1). Open wires get `SearchOrigin` and `SameNumberByACR` (by arc length).
- **A vertex** may be the first or last section only ("A vertex may be added to the set of sections only as first or last section").
- **History:** `GeneratedFace(edge)`: ruled, the face each edge of every section but the last makes; smoothed, the face each edge of the first section makes. `Generated(S)` for any section's edge or vertex. `FirstShape`, `LastShape`. An edge the matching split or replaced has no `GeneratedFace` (§2, *Silico's OCCT*).
- **Status** (`GetStatus`, `BRepFill_ThruSectionErrorStatus`): `Done`, `NotDone`, `NotSameTopology`, `ProfilesInconsistent`, `WrongUsage`, `Null3DCurve`, `Failed`.

**What FreeCAD doesn't check:** that the sections' wires pair as the user means (L9b), that the sections follow one another along the loft without doubling back (L18), and that the solid is valid or doesn't overlap itself.

## 2. Edge cases, probed

### FreeCAD 1.1.3

PartDesign Loft, `Refine` false, sketches on the body's origin planes, a section above the profile offset along its normal. Each row: status, BRepCheck's verdict, volume, and counts. Bounding boxes aren't given: FreeCAD's `BoundBox` of a B-spline face is its poles', not its own.

| Case | FreeCAD 1.1.3 | By hand | What Silico must do |
|---|---|---|---|
| L3: squares 10 and 20 a side, 30 apart, ruled; and smooth | valid, 7,000, 6/12/8; smooth the same | 7,000: a frustum, (h/3)(A₀ + A₁ + √(A₀A₁)) | Build it |
| L4: circles r 5 and r 10, 30 apart, ruled and smooth | valid, 5,497.787144, 3/3/2 | 1,750π | Build it |
| L5: circles r 5, 10, 5 at 0, 10, 20, ruled | valid, 3,665.191429, 4/5/3 | two frusta, 3,500π/3 | Build it |
| L5, smooth | valid, 4,502.949484, 3/3/2 | no closed form: a B-spline through three circles | Build it; FreeCAD's volume the oracle's |
| L19: squares 10, 20, 10 at 0, 15, 30, ruled; smooth | valid, 7,000, 10/20/12; smooth valid, 8,600, 6/12/8 | ruled: two frusta, 2 × 3,500 | Build it |
| L6: square 10 to circle r 5, 20 apart, ruled (smooth the same) | valid, 1,790.476320, 7/15/10 | (20/3)(100 + 25π + 200√2/π): the circle cut into four quarter arcs at the square's corners' angles, each side ruled to its arc by parameter, the prismatoid's (h/6)(A₀ + 4Aₘ + A₁) | Build it |
| L17: triangle to hexagon, both of circumradius 5, 10 apart, ruled | valid, 487.139289, 8/18/12 | 1,125√3/4 = 487.139290: the triangle's sides cut where the hexagon's corners' angles meet them, then matched corner to corner | Build it |
| L7: square 10 to the same square turned 45°, 20 apart | valid, 1,804.737854, 6/12/8, ruled and smooth | (1,000/3)(4 + √2): each corner ruled to the corner 45° round, the midsection a square through the matched corners' midpoints, of area 25(2 + √2), in (h/6)(A₀ + 4Aₘ + A₁) | Build it: a turned section twists the loft by its turn, as it must |
| L15: L3's squares equal (10), the section drawn clockwise | valid, 2,000 | 2,000 | Build it, whichever way a section is drawn |
| L16: two squares 10, the second 30 to the side, 20 apart, ruled | valid, 2,000 | 2,000 by Cavalieri | Build it |
| L8: circle r 5 to a point 15 above, ruled and smooth | valid, 392.699082, 2/3/2 | 125π, a cone | Build it |
| L9: annulus r 20 and 12.5 to r 7.5 and 4, 20 apart (TestLoft's cones) | valid, 8,042.477193, 4/6/4 | 2,560π | Build it |
| **L9b: L9 with the section's circles drawn inner first** | **valid, 3,974.114707**: the outer circle lofted to the inner, the inner to the outer | 2,560π | Build 2,560π: pair each section's outer loop with the next's, its hole with its hole (decision 4) |
| **L1: TestLoft's unit squares, one on XY at the origin, one on XZ from (0, 1) to (1, 2) in its sketch, both drawn by `TestSketcherApp` (from the top left corner, clockwise)** | valid, 1, 6/12/8, area 7.236068; `check(True)` clean | TestLoft's 1: each profile point (x, y, 0) ruled to (x, 0, 1 + y), whose Jacobian 1 + y − t integrates to 1 | Build it, 1, whichever way either sketch was drawn (decision 3) |
| **L1, the same squares, the profile drawn from its bottom left corner counter-clockwise** | **valid, 0.5, area 6.748651**; `check(True)`: "BOPAlgo SelfIntersect" (by the port review) | each (x, y, 0) ruled to (x, 0, 2 − y): its Jacobian 2 − y − 2t changes sign, so the solid passes through itself, and 0.5 is the overlap cancelled | Never: the same geometry, a twisted solid, chosen by the drawing order (decision 3) |
| L1, the section drawn from each of its four corners | 0.5 each time | | FreeCAD's: only the first section's walk matters |
| L3, the 20 square drawn from each corner, each way | 7,000 each time | | |
| L10: TestLoft's closed loft, four circles r 10, 40 from the axis on XZ and YZ | valid, 85,105.57887, 2/4/2 | TestLoft asserts > 80,000; a torus of the same circles would be 2π² × 40 × 100 = 78,956.835 | Build it |
| **L18: squares at 0, 20, then 10 (out of order), ruled** | **valid, 1,000,** 10/20/12 | the loft doubles back over 10 to 20: 2,000 − 1,000, the overlap cancelled | Refuse: the solid overlaps itself |
| L11: two sections on one plane, centred alike | "Segments of a Loft/Pad do not have sufficient separation" (their centres coincide) | | Refuse, naming the two |
| L11b: two squares centred alike on XY and XZ (Silico's OCCT, by the port review) | not probed in FreeCAD: its centre rule refuses it | | Refuse, naming the two: OCCT builds a "valid" solid of volume about 0 that the self-overlap check fails |
| L12: annulus to a disc | "Sections need to have the same amount of wires or vertices as the base section" | | Refuse, naming the sections and their hole counts |
| L13: subtractive, no base | **valid, 1**: the tool itself | | Refuse at the gate: a cut needs a base |
| L14: an open profile | "Wire is not closed." | | Refuse, as a pad's profile is |
| L2: TestLoft's subtractive, the profile drawn bottom left counter-clockwise | status `Valid`, **BRepCheck invalid, volume 0** (its tool 0.5) | TestLoft's 1, with `TestSketcherApp`'s squares | Refuse the invalid result (`checked_result`) |

### Silico's OCCT

`sweepprobe`'s lofts: `ThruSections(solid, ruled)`, `SetMaxDegree(5)`, `CheckCompatibility(true)`, as FreeCAD calls it, each case 50 times in each of three processes. **Every case gave the same bytes 50 times in 50, and the three processes the same output.**

| Case | Silico's OCCT | Its faces | `GeneratedFace` of each section's edges | By hand |
|---|---|---|---|---|
| squares 10 and 20, ruled; smooth | valid, 7,000; the same bytes | 2 planes, **4 B-splines** | the first section's 4 | 7,000 |
| circles r 5 and r 10, smooth | valid, 5,497.787144 | 2 planes, a cone | the first's 1 | 1,750π |
| circles r 5, 10, 5, ruled; smooth | valid, 3,665.191429; 4,502.949485 | ruled 2 cones; smooth a B-spline | ruled: each section's but the last; smooth: the first's | 3,500π/3; FreeCAD's 4,502.949484 |
| circle r 5 at z 0, square 10 at z 10, circle r 5 at z 20 (the tests review's probe) | ruled valid, 1,790.476320, 12/25/15; smooth valid, 1,860.994634, 7/15/10 | 2 end faces and 10 walls ruled, 5 walls smooth: each circle cut at its vertex and at the square's corners' angles, and the side at x = 5 by the ray through both circles' vertices | | ruled: two L6 halves 10 high, (20/3)(100 + 25π + 200√2/π); smooth: FreeCAD's, in the oracle |
| square 10 to circle r 5, ruled (smooth the same) | valid, 1,790.476320, 7/15/10 | 2 planes, 5 B-splines: the side at x = 5 is cut at its middle, where the ray through the circle's one vertex (at angle 0) meets it | **3 of the square's 4 sides: the cut side's face is missing** | (20/3)(100 + 25π + 200√2/π) |
| triangle to hexagon, ruled | valid, 487.139290 | 2 planes, 6 B-splines | **none: every side was cut, so none has a face** | 1,125√3/4 |
| circle r 5 to a point | valid, 392.699082 | a plane, a cone | the circle's 1; no `LastShape` | 125π |
| square to the square turned 45° | valid, 1,804.737854 | 2 planes, 4 B-splines | 4 | (1,000/3)(4 + √2) |
| squares at 0, 20, 10 | valid, 1,000, **overlaps** (`BRepAlgoAPI_Check`) | 10 planes | | |
| L1's squares, the profile drawn bottom left counter-clockwise; drawn as `TestSketcherApp` (by the port review) | valid, 0.5, **overlaps**; valid, 1, check clean | | | 1 |
| two squares, or two circles, centred alike on XY and XZ (by the port review) | each "valid", volume about 0 (−0.000000 to 0.000002), **overlaps**; none hangs | | | |
| circles r 10 at 30, then r 5 at 0 (the profile on top) | valid, 5,497.787144 | | | 1,750π |
| an octagon r 3 to a circle r 2, 4 apart, smooth (the stress test's kind) | valid, 74.563373, 10/24/16 | 2 planes, 8 B-splines | 8 | |
| **OCCT's 10% snap** (the port review's and tests review's probes, `CheckCompatibility(true)`): L6 (the square first) with the square turned 10°, 30°, 38.5°, 39°, 40°, its walk started at each corner, each way; the same reversed (the circle r 5 first, then the square); circle, square, circle with the square turned 10° and 60°; a square 10 to a pentagon of circumradius 7 with a corner at 50° | L6 square first: 7/15/10 from all eight walks at 10° (1,790.307137), 30° (1,789.500746), and 38.5° (1,789.641166), the side cut outside the 1.0 band and the circle's vertex already matched; from 39°, 6/12/8 from every walk (the cut 0.95 from a corner, inside the band: 5 − 5 tan θ = 1 at 38.66°). **Circle first:** at 10°, 7/15/10 from three starts and **6/12/8, 1,772.543454, from the fourth** (its corner at 325° snapped to the circle's vertex, a 35° twist); at 30° the same split (1,787.134068); at 38.5°, 6/12/8 from every start (1,789.847042): on the circle the band is 10% of an arc, up to 36°; circle, square, circle **not done** from one start at 10° and from one at 60°; the pentagon's corner merged with the square's 45° corner from every start (8 columns, not 9) | | | |
| **Decision 3(a)'s matching** (`matchprobe`: each later section's walk chosen by the rule, `CheckCompatibility(false)`): L1 with the profile walked each of its eight ways, ruled and smooth; L3 (the 20 square drawn clockwise from another corner); L16; L19; L7 | **L1 valid, 1, check clean all sixteen times,** the chosen walk's sum 0 and the next best 4; L3 7,000 (sum 200, next 1,000); L16 2,000 (0, next 400); L19 7,000; L7 1,804.737854, its two candidates tied at 117.157 | | | 1; 7,000; 2,000; 7,000; (1,000/3)(4 + √2) |

What it shows:

- **A ruled loft's flat sides are B-spline surfaces,** even between two parallel lines (the squares' frustum): valid and of the right volume, but not planes, so a sketch can't be placed on them (`face_plane` takes planar faces) until a later step recognizes a planar B-spline, and a measure of the face reads it as a B-spline.
- **`GeneratedFace` loses faces wherever the matching cut an edge** (the square to the circle, the triangle to the hexagon), so names can't come from it; the kernel must take them from `Generated` or from each face's boundary (§3).
- **The self-overlap check catches L18,** as it catches the sweep's (docs/ports/sweep.md, decision 6).

## 3. Topological naming

### What FreeCAD does

`MapperThruSections` names each wall face from `GeneratedFace`: ruled, from its edge on the section before it; smoothed, from its edge on the first section; the ends from the first and last profiles through `FirstShape` and `LastShape`; op code `LFT`. Faces whose edge the matching cut have no `GeneratedFace` and are named from their neighbours. `testPartDesignElementMapLoft` counts a loft of a 1 square to a 2 square 3 above: 6 faces, 12 edges, 8 vertices, volume 7; `testPartDesignElementMapSubLoft` the cut, 11/24/16, 993. `testPD_TNPSketchLoftSketchMove` is `pass # TODO`.

### What Silico names

Proposed, the step's scheme (docs/ports/sweep.md, decision 8):

| Element | Its sources | Its name |
|---|---|---|
| a ruled wall face | its edges on the two sections it joins | `l0000001.loft.Face(G s0000001.sketch.Edge.<a>, G s0000002.sketch.Edge.<b>)` |
| a smoothed wall face | its edges on the first and last sections (a closed loft's first) | `Face(G s0000001.sketch.Edge.<a>, G s0000003.sketch.Edge.<c>)`, and the cause of its start column where two would be alike (below) |
| an edge along the loft (one for each span ruled, one through every section smooth) | its two ends (below) | `…Edge(G s0000001.sketch.Vertex.<p>, G s0000002.sketch.Vertex.<q>)`, two corners matched |
| a section's edge between two walls (a middle section's, ruled) | that section's curve | `…Edge(G s0000002.sketch.Edge.<b>)` |
| the first and last faces | the first and last sections' regions | as a pad's start and end: the first `modified`, the last generated |
| a point section's apex | the point | `…Vertex(G s0000003.sketch.Vertex.<p>)` |

**Where the matching cuts a curve,** its pieces share its name, so elements would collide. In L6 the circle is cut into five arcs (at the square's four corners' angles and at its own vertex), and the square's side at x = 5 into two halves by the ray through that vertex: five walls, of which the two on the cut side are both `(G side, G circle)`. Circle, square, circle (smooth or ruled) has five walls the same way (§2). Ranks along a curve fail: whichever piece starts at angle 0 changes when a section turns, and the ranks move silently. So the names come from what made each cut, which the core knows because it cuts the loops itself (decision 3):

- **Columns.** The matching joins the sections' points into *columns*, one point on every section: one for each matched corner, or, where the core cuts, one for each ray, drawn through some section's vertex and carried to every other. A column's *cause* is its point (a sketch point, or a circle's vertex at angle 0) on the first section, if it has one there; or else, in an open loft, its point on the earliest section that has one (so a section inserted later keeps every cause), and in a closed loft, its point least by the ID that names it (a sketch point's own ID, or, for a circle's vertex at angle 0, which is no member of the sketch's points, its circle's ID; a sketch point first on equal IDs) and then by its sketch's ID (IDs are unique only within a sketch, and a copied sketch shares them; this order needs no section order, so a closed loft run the other way keeps its causes): a corner, or a circle's vertex at angle 0, `Vertex(U …Edge.<circle>)` (M3.6, S4). Every column has one, since every ray is drawn through one, and no two columns share one. A point section's apex is in every column and is no cause.
- **A side edge** is named by its two ends: each end's sketch point, if its section has one in the column, or else the curve that end cuts; and, if neither end is a sketch point, the column's cause as well. Ruled circle, square, circle, at corner c: `Edge(G s2…Vertex.<c>, G s1…Edge.<circle>)` and `Edge(G s2…Vertex.<c>, G s3…Edge.<circle>)`, one for each span; at angle 0, `Edge(G s1…Vertex(U s1…Edge.<circle>), G s2…Edge.<side>)` and `Edge(G s3…Vertex(U s3…Edge.<circle>), G s2…Edge.<side>)`. Smooth, the edge through corner c runs from circle to circle: `Edge(G s2…Vertex.<c>, G s1…Edge.<circle>, G s3…Edge.<circle>)`, which follows corner c when the square turns. A closed loft's side edge, both of whose ends are on the first section, is named by its column's cause.
- **A cut point** (a column's point on a section with no sketch point in the column) is named by the curve it cuts and the column's cause: the square's point at angle 0, between the two circles, `Vertex(G s1…Vertex(U s1…Edge.<circle>), G s2…Edge.<side>)`.
- **A wall face** is named by the curves it joins (ruled, the two sections' it joins; smooth, the first and last sections', a closed loft's the first section's), and where two walls would be named alike, each adds the cause of the column it starts from, walking each loop counter-clockwise as the first section's sketch sees it (its stored x and y, carried to every section by the matching), never by the loft's direction, which moving a section to the other side or reordering a closed loft would reverse: L6's cut side's walls are `Face(G s1…Vertex.<corner at (5, −5)>, G s1…Edge.<side>, G s2…Edge.<circle>)` and `Face(G s2…Vertex(U s2…Edge.<circle>), G s1…Edge.<side>, G s2…Edge.<circle>)`. No ranks: the names don't hang on which way a curve was drawn or where its arcs begin, and a wall whose cut moves to another side loses its name, breaking its references loudly. L10's two walls, bounded by the same two columns, start from different ones.
- **A section's cut edge** (a rim arc, or a middle section's edge between two walls) is named from the elements above it (N1's `U` form, an edge named by every named face it bounds, docs/ports/naming.md): `Edge(U <end face>, <wall>)`, `Edge(U <wall>, <wall>)`; a closed loft's arc on its first section, which one wall bounds on both sides, `Edge(U <wall>)`. The kernel drops OCCT's answers for those edges, as the sweep's kernel drops its path's ends (docs/ports/sweep.md, §3).

Every name has at most three sources (a wall's two curves and a cause; a side edge's two ends and a cause), within the five a name keeps (`MOST_SOURCES`, crates/silico-core/src/naming/build.rs), whatever the number of sections. Sources are written in the builder's order (vertices before edges, then by input); the examples show what each name holds.

The kernel pairs each face with its edges on each section from the faces' own boundaries. This is the naming risk the plan gave loft: medium to high, and higher for smoothed lofts of several sections.

## 4. FreeCAD's history

`git log --follow 1.1.3 -- src/Mod/PartDesign/App/FeatureLoft.cpp` has 59 commits, 19 with "fix" in their subject (63 on main). These change behavior:

| Commit | What | In Silico |
|---|---|---|
| `c82e4117e9`, `d435e15a97` (2015) | PartDesign's loft: profile, sections, ruled, closed | The feature (§7) |
| `e876d9aa81`, `45aca9fb55` (2015) | The result turned outward; the top face placed | An inside-out result refused (`checked_result`), never turned |
| `98a0e30582` (2015) | A crash: the wire index wasn't advanced | Sections paired by role, never by index (decision 4) |
| `7803740edd` (2021); `ecf7e51ab3` (2024) | A subtractive loft with no base made an error; then the error was removed with the old TNP code | `loft_cut` needs a base, at the gate |
| `03a8ff7841` (2021) | A solid's face as a section | Not in the first loft: sections are sketches |
| `4483c7afd1` (2021) | Point sections, first or last | A section may be one point, first or last (decision 5) |
| `b428fb2afa` (2021) | `Base::Exception` handled | Refusals are data |
| `088f51632b` (2023, #6156) | `Closed` fixed; only the profile may be a vertex when closed | `closed` (decision 6) |
| `fa8f29aed4`, `4925957185` (2024) | Element maps from the maker | Names from history, with both sections' sources (§3) |
| `9ee2c74545` (2024, #5855) | Consecutive sections whose centres coincide refused (they crashed or froze OCCT) | The same rule, naming the two, beside the one-plane rule (§7) |
| `256ad7a01a` (2024, #16630) | A sketch's picked element takes the whole sketch | A section is a sketch whole |
| `0c59bfc718` (2024) | `Closed` ignored for fewer than three profiles | Refused at the gate, not ignored (decision 6) |
| `eb52dd4a9a`, `23d93e45ff` (2025) | The one-solid rule, with and without a base | As every sketch feature's (M3.6, S5) |
| `48785dfd0e` (2025, #19545) | A crash on a null section | The gate checks each section is a sketch before the loft |
| `9a5d934eab` (2025, #19183) | The last face for curved section faces: Bullseye, Cheese, Simple | Sections are planar sketches; the last face is made on the last section's wires |
| `fceab772d2` (main, 2026-09, #6130) | Each section's wires sorted by nesting, so outer pairs with outer | Paired by role from the start (decision 4) |

## 5. FreeCAD's tests

| Test (1.1.3) | What | Port |
|---|---|---|
| `TestLoft.testSimpleAdditiveLoftCase` | L1: a unit square on XY, one on XZ above it: 1 | The oracle, FreeCAD's sketches drawn as `TestSketcherApp` draws them, so FreeCAD's 1 is TestLoft's own and independent of Silico's walk; Silico's must give 1 for every drawing (decision 3), as worked by hand in §2 |
| `TestLoft.testSimpleSubtractiveLoftCase` | The same cut from a 1 × 1 × 2 pad: 1 | The oracle, as above |
| `TestLoft.testClosedAdditiveLoftCase` (#6156) | L10: four circles closed round: > 80,000 (85,105.58) | The oracle, the volume FreeCAD's to its tolerance; sketched on XZ and YZ, so it needs no construction plane |
| `TestLoft.testPadOnLoftBetweenCones` (#15138) | L9, then a pad of the loft's top face 10: 2,560π, then 2,560π + 402.5π; the loft's faces 4, top and bottom areas | The oracle, the top 20 up (a construction plane, decision 7); the pad on the loft's top by a sketch on that face |
| `TestLoft.testTwoFacesAdditiveLoftCase` (#19183) | A loft between two faces of a pad, curved edges | Not ported: sections are sketches; the shape's sketch on each face, lofted, stands in |
| Main's six #6130 tests | Inner and outer wires in either order | Silico's own: L9 and L9b both 2,560π |
| `TestTopologicalNamingProblem.testPartDesignElementMapLoft` | 1 square to 2 square 3 above: 7, 6/12/8 | The rebuild's names, on the recorded history; by hand, (3/3)(1 + 4 + 2) = 7 |
| `…testPartDesignElementMapSubLoft` | The same cut from a 10 mm box: 993, 11/24/16 | The oracle |
| `…testPD_TNPSketchLoftSketchMove` | `pass # TODO` | Silico's own: a section's sketch moved, the loft's names kept |
| `TopoShapeExpansionTest.makeElementLoft`, `TopoShapeMakeShape.thruSections`, `TopoShapeTest.testAppPartMakeLoft` (Part) | Lofts of wires: 250 for two 5-square wires 10 apart, and names | The kernel request's tests, by hand |

## 6. SolidWorks and Fusion

docs/ux/solidworks.md (§5, *Loft*) and docs/ux/fusion.md (*Loft*) have them, each line with its source. What they settle:

- **Behavior (SolidWorks):** "Lofts are created based on the order of profile selection. For each profile, select the point from which you want the path of the loft to travel"; "Only the first, last, or first and last profiles can be points"; *Close loft* "connects the last sketch and the first sketch automatically"; connectors to change which points match; start and end constraints; guide curves and a centerline.
- **The dialog (Fusion):** *Profiles* in a table with *Reorder*, an end condition for the first and last, *Rails* or *Centerline*, *Closed*, *Tangent Edges*, and *Operation*. "Fusion maps the matching corners between sections in a predictable, repeatable way", for closed sections with the same number of corners.
- **Planes:** SolidWorks' Reference Plane and Fusion's Offset Plane, "a construction plane at a specified distance from an existing face or plane", the usual way sections get their heights.

## 7. What Silico does

Proposed, for the maintainer (decisions below).

### The sections

A loft's sections are sketches, two or more, in order. Each is read by the profile's reader (M3.5): one region, an outer loop and its holes, or one point that isn't construction (the first or last section only, decision 5). Then:

- **Same holes:** every section that isn't a point has as many holes as the first; a different count is refused, naming the sections and their counts (L12).
- **Paired by role** (decision 4): each section's outer loop with the next's outer loop, its hole with its hole; with more than one hole, decision 4 settles the pairing.
- **The walk** (decision 3): each loop sent from a start and in a direction the core sets, never the sketch's curve order (L1, L9b).
- **Where they lie:** two consecutive sections on one plane, or whose centres coincide (FreeCAD's rule, `9ee2c74545`: L11, L11b), are refused, naming them. Sections that double back (L18) are refused by the kernel's self-overlap check.
- **Closed** needs three sections or more, none a point (decision 6).

### The kernel request

`Op::Loft { sections, ruled, closed }`: each section a face (from `MakeFaces`) or a point, in order, each loop walked from the start and in the direction the core matched (decision 3). It builds one `ThruSections` for the outer loops and one for each pair of holes, `SetMaxDegree(5)`, `CheckCompatibility(false)` always: the core sends wires already matched and cut (decision 3), each with as many edges, every column's cause with them, so OCCT neither re-picks the walks (`ComputeOrigin`, L1's tie; a square to a slot ties the same way) nor cuts by its own polar method, whose 10% snap makes the result hang on the walks' starts (§1, §2). (With matching on, OCCT would send any loft with a point section down its polar branch, the point a closed wire of one degenerate edge that never lowers the continuity, BRepOffsetAPI_ThruSections.cxx:301–315, so a square to a point counts 4 edges against 1.) It runs single-threaded, faces the ends on the shells' end wires and assembles the solid without sewing, as the sweep's request does (docs/ports/sweep.md, decision 7); and replies `Built` with each face paired to its edges on every section (§3). Its refusals are data: OCCT's throw, a loft not done with its status by name (with matching off only `WrongUsage`, `Null3DCurve` from `BRepFill_Generator`, and `Failed` can come; `NotSameTopology` and `ProfilesInconsistent` are set only by `BRepFill_CompatibleWires`, which never runs, so the core owns what they guarded: every section closed, as many edges each, walked consistently), and the results checked as the sweep's are: invalid, inside out, overlapping itself. The fake kernel's symbolic loft as the sweep's.

### The `loft` and `loft_cut` types: **proposed, for the maintainer**

```json
{
  "id": "l0000001", "type": "loft", "v": 1, "name": "Loft",
  "sections": ["s0000001", "s0000002", "s0000003"],
  "ruled": false,
  "closed": false
}
```

- **`base`:** optional for `loft`, required for `loft_cut`, as the sweep's; left out when there's none (a first solid, as in the example), never `null` (D6, M3.6).
- **`sections`:** two or more sketches before this feature, none twice, in the loft's order (SolidWorks' "order of profile selection", Fusion's profile table). FreeCAD's `Profile` is the first.
- **`ruled`:** FreeCAD's `Ruled`: true, each pair of sections joined by ruled faces; false, one smooth surface through them all. Neither SolidWorks nor Fusion has the word; their default is the smooth loft, so false is the dialog's default.
- **`closed`:** the last section joined back to the first (SolidWorks' *Close loft*, Fusion's *Closed*).
- **Later fields,** each added without renaming anything: a start point for a section (decision 3), end conditions, rails and a centerline, and a loft from a model's face.

**The gate's refusals** (`invalid_input`, from the text alone, every one at once):

| Refusal | Parameter |
|---|---|
| Fewer than two sections | `sections` |
| A section that isn't a sketch before this feature, or one named twice | `sections.N` |
| `closed` with fewer than three sections | `closed` |
| `loft_cut` with no `base`; a `base` that isn't a feature with a solid before this one, or one another feature consumes | `base` |

```json
{"code": "invalid_input", "message": "loft l0000001 is closed with 2 sections: a closed loft joins its last section back to its first, which takes 3 or more", "feature": "l0000001", "elements": [], "elements_total": 0, "parameter": "closed", "cause": null, "suggestion": "add a section, or set closed to false", "candidates": [], "ranking": [], "advice": null}
```

**The rebuild's refusals:**

| Refusal | Code | Parameter | Elements |
|---|---|---|---|
| A section's profile (open, crossing, several regions), as a pad's | as M3.5's | `sections.N` | its curves |
| A point section anywhere but first or last, or in a closed loft | `invalid_input` | `sections.N` | the point |
| Sections with different hole counts | `invalid_input` | `sections.N` | none; the counts in the message |
| Two consecutive sections on one plane, or centred alike | `invalid_input` | `sections.N` | none |
| A section whose plane holds the loft's direction (decision 3) | `invalid_input` | `sections.N` | none |
| Where the core cuts: a loop not star-shaped about its centre, or two of its vertices in one column (decision 3) | `invalid_input` | `sections.N` | none; the section in the message |
| OCCT threw, or isn't done | `kernel_failed`, its status by name | none | none |
| The solid overlaps itself (sections doubling back) | `kernel_failed` | `sections` | none |
| The result invalid, or inside out | `invalid_result` | none | none |
| More than one solid, or nothing changed | as M3.6's S5 and S7 | | |

```json
{"code": "invalid_input", "message": "loft l0000001's sections don't match: s0000001 has 1 hole and s0000002 has none, and a loft joins each section's holes to the next's", "feature": "l0000001", "elements": [], "elements_total": 0, "parameter": "sections.1", "cause": null, "suggestion": "give every section the same number of holes, or loft the outer shape and cut the hole after", "candidates": [], "ranking": [], "advice": null}
```

The messages are drafts; the codes, parameters, and elements are the design.

**Names:** §3. **Patterns, timeline, suppression:** as the sweep's: `copies.features` takes a loft and a loft cut, and a loft is a child of every section's sketch.

### Planes for its sections

A section today sits on an origin plane through the origin or on a planar face (M5.9). That already lofts between perpendicular planes (L1, L10, TestLoft's closed case) and from an origin plane to a face, but not between parallel planes at a distance, the commonest loft, without a solid to sketch on. So the plan puts construction planes first (open decision 9, its recommendation (a): an offset plane from an origin plane or a planar face, Fusion's Offset Plane and SolidWorks' Reference Plane, sketched on as a face is, and a mirror plane). This note needs only that from it (decision 7).

### The stress test

Kind 8 builds `ThruSections(solid)`, smooth, with OCCT's defaults (maximum degree 8, matching on), of two to four sections each a circle or a jittered octagon on planes square to z: 55 cases in the reference, the same bytes on both platforms, none invalid, and three refused "StdFail_NotDone: BRep_API: command not done" (cases 481, 558, and 591, each mixing circles and octagons; 558's sections out of order along z). It has never built a ruled loft, FreeCAD's maximum degree 5, a point section, a closed loft, a section with a hole, or sections on planes that aren't parallel. **So the loft's call joins the stress test first,** as the sweep's does, its reference by addition with the maintainer's OK.

### Protected files the steps touch

As the sweep's (docs/ports/sweep.md, §7): the stress reference, by addition; the schema, `add_feature`'s and `remove_feature`'s contracts and MCP's tools, with `loft` and `loft_cut`; the naming scheme's files; and a new `tests/oracle/lofts.silico` with `tests/determinism/oracle-reference.json`'s entries, by addition. The harness learns PartDesign Loft, `Ruled` and `Closed`, and draws each FreeCAD section as FreeCAD's own test draws it. Only the first section's drawing can steer FreeCAD (`ComputeOrigin` picks every later walk itself, §2's L1 rows), so for Silico's cases the harness draws the first section in the walk Silico matched, and a case where FreeCAD's rule (plain distances after its in-plane offset) and Silico's (squared, after carrying) pick differently is a recorded divergence, its hand value deciding, not a harness detail.

## 8. Proposed steps

For docs/roadmap/m6-features.md, after the sweep's (docs/ports/sweep.md, §8). Construction planes are open decision 9's, so their row is the plan's; the loft needs only an offset plane from it. "M6.L" numbers them in this note only.

| Step | Needs | Builds | Done when |
|---|---|---|---|
| M6.L1 Lofts in the stress test | This note | **The stress test** gains the loft's call: `ThruSections` ruled and smooth, maximum degree 5, the walks as decision 3 matches them, two to four sections, a point first or last, closed, a hole, sections on planes at an angle; its reference by addition, with the maintainer's OK. **Probes,** each on wires the core matched and cut, matching off: §2's snap cases (L6 turned 10°, 30°, 38.5°, 39°, 40°, square first and circle first; circle, square, circle turned 10° and 60°; the square to the pentagon), each from every walk start, giving the same bytes and the columns decision 3 cuts (five walls for L6 at every turn but where the circle's vertex's ray lands within 1e-7 of a corner, at 45°); a square to a slot; a square with a side split in two to a square; a square, the square turned 45°, and a point above them; a cut 1e-6 from a vertex (a sliver piece, valid or not); an L section (legs 10 × 2) and a U channel to a rectangle, with OCCT's matching on, to record FreeCAD's result for the refusal; the port review's mirrored hole (a circle hole at (0, −5) on XY to a triangle hole at (0, 0, 10) on XZ, in squares centred (0, 1) and (0, 0, 15)), through FreeCAD, to record its cuts against the core's, M6.L3's offset bore with its second plane turned +30° about y, where OCCT turns the hole the other way (the port review's FreeCAD run: its cuts at ±75.964° and ±104.036°, the core's at ±63.435° and ±116.565°; turned −30°, FreeCAD's are the core's); and the pentagon on a plane turned +30° (the port review's FreeCAD run: centred (−5, 0, 20), valid, 4,882.577754, its cuts OCCT's turn the other way; centred (5, 0, 20), 5,343.253526, its cuts the core's; centred (25, 0, 20), past the tilt, 6,228.885718, and (−25, 0, 20), 3,985.039111, OCCT's turn the other way; centred (0, 0, 20), 5,111.65382, the core's); a point section and a closed loft with matching off; a closed loft of squares; sections whose plane holds the loft's direction | **Both platforms** give the reference's bytes, ten runs; the kind's verdicts and the probes' answers recorded here |
| M6.L2 The loft in the kernel | M6.L1, the sweep's kernel request (its end faces and checks) | **The request:** `Op::Loft`, as §7 has it. **Its history:** each face with its edges on every section, from the faces' boundaries where `GeneratedFace` has none. **Its refusals as data,** and the self-overlap check. The fake kernel's symbolic loft | **Hand values:** 7,000; 1,750π; 3,500π/3; (20/3)(100 + 25π + 200√2/π); 1,125√3/4; (1,000/3)(4 + √2); 2,000 twice; 125π; 2,560π; a square 10, the square turned 45° 20 above it, and a point 10 above that, ruled, (1,000/3)(4 + √2) + 1,000/3 = 2,138.071187, 9/16/9, its squares matched as L7 alone (FreeCAD's 2,373.773448, 17/32/17, = (10/3)(400 + 150√2) + 1,000/3, OCCT's polar branch taken because the point counts: a recorded divergence, both by hand, the tests review's probe); L6 with the square turned 39° and 40°, five walls, 7/15/10, 1,789.676352 and 1,789.759034 by Simpson's rule (exact for ruled sections, the tests review's), as at 10° (FreeCAD's four, the snap: a recorded divergence); L6 at exactly 45°, four walls, (20/3)(100 + 25π + 200√2/π) by symmetry; at 45° − 1e-9 rad, the circle's vertex's ray within 1e-7 of the corner, four walls (the vertex taken); at 45° − 1.5e-8 rad, four walls (the circle's points 7.5e-8 apart, within 1e-7, so the columns merge on every loop though the square's are 1.5e-7 apart), and the same with the circle first (so a merge decided by whichever loop comes last fails one); at 45° − 3e-8 rad, five walls (1.5e-7 and 3e-7 apart); at 45° − 1e-7 rad, the cut about 1e-6 from the corner, five walls (so a tolerance of 0, 1e-8, or 1e-6 fails one, and so does deciding each loop on its own); the circle r 5 first, then the square turned 10° and 30°, from every walk start, 7/15/10, 1,790.307137 and 1,789.500746, as square first (FreeCAD's 1,772.543454 and 1,787.134068 from one start each: a recorded divergence); L1's 1, its walks as decision 3 matches them, each to 1e-7 of its value and valid, and with its area, centre of mass, and tight bounding box worked by hand and §2's counts (so L16's sideways 30 is checked: its volume is the same without it); smooth three circles FreeCAD's 4,502.949484. **Refused as data:** L18 and L11b (overlapping); wires of unequal edge counts sent with matching off (the request's own check, before OCCT, since OCCT would read past the first wire's count). **History,** every name written out by hand from §3: the square to the circle's five walls (three by a side and the circle, the cut side's two with their bounding causes), its five side edges and cut points, and the top rim's five arcs each named from its wall and the top face; the same with the cut side drawn the other way, every name the same; the triangle to the hexagon's six walls by a pair of sides, no two alike; the ruled circle, square, circle's ten walls, ten side edges, and cut points, the square's point at angle 0 among them; the smooth one's five walls, five side edges, and cut points (the tests review's probe: smooth 1,860.994634, 7/15/10; ruled 1,790.476320, 12/25/15); circle r 5 at z 0, circle r 10 at z 10, square 10 at z 20, ruled, 1,750π/3 + (5/3)(200 + 200π + 800√2/π) = 3,813.337477 by hand (a frustum and a prismatoid; 3,813.337476, 12/25/15, the tests review's probe), whose first span's five walls all join the two circles, told apart by their starting causes, and whose side edges there run from cut point to cut point (named with their corner as the cause); L10's two walls, two side edges, and two arcs. **Determinism:** two workers and the pool give the same bytes |
| Construction planes | Open decision 9 | The plan's row: an offset plane from an origin plane or a planar face, sketched on, and a mirror plane | As the plan's |
| M6.L3 The loft feature | M6.L2, construction planes, the scheme before it on main | **The types:** `loft` and `loft_cut` (a schema change). **The sections' reading** and every refusal of §7. **Names** (§3), and the naming scheme. **Patterns.** **The oracle:** `tests/oracle/lofts.silico` | **FreeCAD:** TestLoft's 1.1.3 cases but the two faces, and the TNP loft cases, match. **Through the document:** squares 10 and 20, 30 apart on an offset plane, 7,000; circles r 5 and r 10, 1,750π; L9 and L9b both 2,560π; L1 1 whichever corner and way its sketches were drawn; L7 drawn each of its eight ways, and with either section's plane reversed, the side edge from (5, −5, 0) always ending at (5√2, 0, 20), the counter-clockwise twist; L7's second square turned 45° − 1e-6 rad and 45° + 1e-6 rad, each to its nearer walk (counter-clockwise, then clockwise: no tie at 1e-9); squares 10 and 20 with the second sketch's plane reversed, 7,000, corner to corner; a fillet on a side edge surviving the top section's resize; a fillet on L6's rim arc above the cut side's wall that starts at the circle's vertex, `Edge(U <top face>, <that wall>)`, surviving the circle's radius changed and the square turned 10° (the cut moving along its side), the arc's ends checked at angles 0 and 55° after the turn, and broken (`reference_broken`) when the square is turned 60° (the cut moving to the next side); a fillet on the smooth circle, square, circle's side edge through the corner at 45° following it when the square turns 60°, the edge checked to pass through (5√2 cos 105°, 5√2 sin 105°, 10); the square, turned square, and point through the document, 2,138.071187; L6 with its circle's plane moved from 20 above the square to 20 below, a fillet on the cut side's wall that starts at the corner (5, −5) staying on it (the start column taken in the first sketch's frame, not the loft's direction); a closed smooth loft of a circle and two squares turned alike (so each corner column holds a point of each), its sections reordered to run the ring the other way, every wall's name kept on its wall (the first section's curve and a cause by least ID); a closed ruled loft of three sections run the other way, the two walls that join the first section keeping their names and the third, whose two sections swap their order in `sections`, changed loudly; a closed loft of a square (its corners at 45°), a circle, and a diamond (a corner at 0°), each centred 20 from Z on a vertical plane through Z at 0°, 120°, and 240°, its x radial, so the circle's vertex at angle 0 and the diamond's corner share a column the square only cuts, run the other way, the cut point on the square in that column and the walls that start from it keeping their names, their cause written by hand, three times: the circle's ID before the corner's point ID (the circle's vertex the cause), after it (the corner), and equal, once with the circle's sketch ID sorting before the diamond's and once after (the corner both times, a point first); the closed smooth loft's two squares drawn with the same point IDs, a corner cause pinned by hand in the scheme's proof file, in both ring orders; a smooth circle, square, circle with a second square, turned alike, inserted after the first, its point IDs sorting before the earlier square's, and again as a copy sharing them in a sketch whose ID sorts before, every wall's name kept (its causes on the earlier square, where a least-ID rule would move them); a square inserted between two others of a ruled loft of squares (no cuts: the walls of the spans it doesn't join keep their names, the rest broken loudly; a section that adds columns cuts every section, and its names change loudly); the naming scheme's proof file, its names exact; an L with legs 10 × 6 (star-shaped about its centre, (4.6, 4.6), inside [0, 6]²) lofted to a circle r 10, built; the side edge from the L's corner (10, 0) ending at the circle's centre plus (7.612432305, −6.484664556), to 1e-7 (from the area centroid it would be (7.828232548, −6.222441256), from the box's centre (7.071067812, −7.071067812)); squares 20, 20 apart, the first with a hole r 2 at (5, 0) and the second a square hole of side 4 at (−5, −5), built and valid, the bore's cuts on the circle at 45°, 135°, 225°, and 315° about its centre, and its volume FreeCAD's to 1e-7 (carried by the sections' centres, its columns would cross); at the matching level, the core's matching given each section's frame (a plane turned 30° needs a face to sketch on until construction planes turn): the same with its second section's plane turned +30° about y (its normal (sin 30°, 0, cos 30°)), its x global Y (so the carry is a quarter turn in the plane, sketch (x, y) to (−y, x)), and its hole a rectangle 4 × 2 at (−5, −5), the bore's cuts at 63.435°, 116.565°, 243.435°, and 296.565° about the circle's centre, each in the column of its corner, (−3, −6), (−3, −4), (−7, −4), and (−7, −6) in the second sketch (so a turn the other way, or a mirror, which give the same four angles, pairs them otherwise; the hole read in its own sketch's frame, 26.565°, 153.435°, 206.565°, and 333.435°); and the port review's mirrored hole, a square of 20 centred (0, 1) on XY with a hole r 2 at (0, −5), to a square of 20 centred (0, 0, 15) on XZ with a triangle hole (0, 12), (−2, 9), (1.5, 9) in its sketch's coordinates, the carry the identity in sketch coordinates, the circle's cuts at 84.639025°, −151.155340°, and −30.596789° about its centre (OCCT's mirrored turn would give −84.639°, 151.155°, and 30.597°), checked on the wires the core sends, not built (its hole's loft leaves the outer loft through the wall below the second section, whichever way the hole is cut; the outer loft alone is valid, 3,200); and the port review's pentagon, a square of 20 centred on XY's origin to a regular pentagon of circumradius 8, its first vertex at 90°, on a plane turned +30° about y, its x the turned X, centred (−5, 0, 20), the square's cuts at 18°, 90°, 162°, −126°, and −54° (OCCT's turn the other way, 9.2276°, 90°, 170.7724°, −104.5872°, and −75.4128°); a U 10 wide and 10 high, its walls 2 thick and its base 6, lofted to a circle r 10 (its centre (5, 5) inside it, the ray toward (1, 10) meeting it three times), refused; a loop with two vertices about 1e-9 rad apart as seen from its centre, at radii 3 and 5, lofted to a circle r 10, its cuts 1e-8 apart on the circle, refused as a merge; each refusal with its code, `sections.N`, and the section named; every gate and rebuild refusal with its code, parameter, and elements. **Determinism:** each rebuild twice, byte for byte |
| M6.L4 The loft dialog | M6.L3, the prototype's Loft approved | **Fusion's Loft:** the profile table with *Reorder*, *Closed*, ruled as its own row, and *Operation* | **OK** writes what the typed `add_feature` would; reordering rows reorders `sections`; **Cancel** restores the text byte for byte |

## Decisions

Each has a recommendation, for the maintainer, or for Fable under his standing brief.

1. **The type words.** As the sweep's decision 1: (a) `loft` and `loft_cut`; (b) one `loft` with an operation. **Recommended: (a),** the pad and pocket pattern.
2. **Sections as a list.**
   - Options:
     - (a) `sections`, every sketch in order, the first among them.
     - (b) FreeCAD's `sketch` (the profile) and `sections` (the rest).
   - **Recommended: (a).** A loft's first section is no different from its last; SolidWorks and Fusion list them all in one table, and reordering is one list's order. (b) would make Reorder move a sketch between two fields.
3. **How sections are matched, and what decides the twist.** OCCT's matching takes the first section's walk as given and picks each later one's by a sum of distances that, in L1, ties exactly between the right solid and a twisted one (§1), so FreeCAD's L1 is 1 or 0.5 by the drawing order; Silico's IDs, which order its curves, are random.
   - Options:
     - (a) **The core matches and cuts,** by geometry alone. A loop's centre is OCCT's (`PlaneOfWire`, BRepFill_CompatibleWires.cxx:165–232): a lone circle's or ellipse's centre, or else the centroid of its edges weighted by their lengths, not of its area, so the rays start where FreeCAD's do; a section's is its outer loop's, and a point section's its point. The outer loops are matched with each other and the holes with each other, each chain on its own, as FreeCAD lofts each wire index on its own (FeatureLoft.cpp 1.1.3:195–230): a loop is carried by its section's rotation and moved from its own centre to its partner's, as OCCT moves each wire by its own centres (BRepFill_CompatibleWires.cxx:651, :1008–1015, :1064–1070), so a hole that moves inside its section keeps its columns in order; the section's centre gives only the loft's direction. OCCT also picks each wire's turn from that wire's own centres (:653–679, its axes flipped by the sign of each wire's own offset), and its `sign` (:665–671) turns any wire it cuts, an outer loop as well as a hole, the other way and off the first plane where the offset between the wire's centres, seen in the plane of the two normals (each taken along that offset), lies outside the angle between them, against the tilt or beyond it (along either normal, or between them, it takes the least rotation); so between planes at an angle OCCT can turn a loop otherwise than the least rotation, and a hole otherwise than its outer loop (the port review's case: a square centred (0, 1) on XY with its hole at (0, −5), to a square centred (0, 0, 15) on XZ with its hole at (0, 0, 10)); the core turns every loop of a section alike, a recorded divergence, FreeCAD's result recorded in M6.L1. For each section after the first, the one before is carried onto its plane, turned by the least rotation that takes its normal to the next's (each normal taken along the loft's direction, from the one section's centre to the next's; none where the planes are parallel) and moved centre to centre. Where every loop has as many edges as the others (each curve one edge) and not every loop is smooth, the next section's walk (every start, both ways) is the one with the least sum of squared distances between its vertices (each curve's ends) and the carried section's, a normal reversed by the sketch's plane counting for nothing, since each is taken along the loft; a tie (to 1e-9 of the sum's scale: L7, a square to the square turned 45°) goes to the twist counter-clockwise about the loft's direction. Otherwise (edge counts differ, or every loop is smooth) the core cuts: every section carried onto the first's plane, each loop is cut where the rays from its centre through every other loop's vertices meet it, so all have the same columns (decided once for each column, across every loop: two columns whose points lie within 1e-7 on any loop are one column, which keeps the vertex on each loop that has one; OCCT's confusion, never its 10%), each walked counter-clockwise about the loft's direction from the column of the first section's least point in the cause order (§3: a point by its ID, a circle's vertex at angle 0 by its circle's). A point section joins every column and changes nothing else (where OCCT's own matching would send the whole loft down its polar branch). A section whose plane holds the loft's direction (its normal square to it) is refused for now, since the rotation's sense is then a guess. Where the core cuts, a loop that some ray from its centre meets other than once (not star-shaped about its centre: an L or a U, whose centre may lie outside it), or a merge that would put two vertices of one loop in one column, is refused, naming the section: OCCT's polar method takes, of several hits, the one nearest the other section's vertex carried onto the loop's plane, and for a miss the loop's point nearest the ray (BRepFill_CompatibleWires.cxx:516–575), which no rule of the core's would match exactly (FreeCAD's result recorded where it builds). The wires go to the kernel matched and cut (§7). By hand: L1 carries the profile exactly onto the section, so the right walk's sum is 0 and the next best 4: volume 1 however either sketch was drawn; L3, L15, and L16 match corner to corner; L7 twists one way whatever the drawing; L6 has five walls at every turn of its square but where the circle's vertex's ray lands within 1e-7 of a corner (45°, to about 1e-8 rad).
     - (b) SolidWorks': each section names its start point ("select the point from which you want the path of the loft to travel"), every loop walked the same way round.
     - (c) FreeCAD's: the first section's walk as the sketch's curves come, OCCT's `ComputeOrigin` for the rest (L1's tie).
     - (d) (a), with an optional `start` on a section, a point of its loop, for the user who wants another twist (SolidWorks' connectors).
   - **Recommended: (a) now, (d) when the dialog needs it.** The solid is then a function of the geometry alone, never the drawing order, the IDs, or rounding, and is the untwisted one where FreeCAD's tie can fall either way (L1). The squared sum makes the choice independent of where the sections sit in their planes, and the carrying makes it see which side of one section faces which side of the next, which no sum can on its own between perpendicular planes (L1's two candidates tie under the squared sum too, until the profile is turned onto the section's plane). The first section's start then decides nothing: a ruled or smooth surface between matched corners is the same whichever corner the walk begins at. (b) asks every user for a point that (a) finds. (c) is L1's 0.5. Cutting in the core, rather than leaving it to OCCT's polar method, is what makes the result not hang on the walks: OCCT's 10% snap gives the circle lofted to the square turned 10° four walls or five by the corner its walk starts at, and leaves circle, square, circle not done from some starts (§2); and the core's own columns are what §3's names are made of. Divergences from FreeCAD follow, each recorded with its hand value: within OCCT's snap band (L6 turned 39° or more: FreeCAD four walls, Silico five; the circle r 5 lofted to the square turned 38.5°, FreeCAD four from every start, and at 10° and 30° from some starts), and where a point section sends FreeCAD's whole loft down the polar branch (a square, the square turned 45°, and a point: FreeCAD 2,373.773448, Silico 2,138.071187, its squares as L7), and a loop cut between planes at an angle where OCCT's `sign` turns it the other way, or a hole OCCT turns otherwise than its outer loop (the pentagon's, the offset bore's, and the mirrored hole's cuts, M6.L3, FreeCAD's recorded in M6.L1). Untested: a closed loft of squares, whose last section is matched to the one before it, not to the first it closes on.
4. **Pairing a section's holes.**
   - Options:
     - (a) Outer with outer and hole with hole; a section of more than one hole refused for now.
     - (b) Several holes paired by a rule (their order around the outer loop's centre, or the nearest centre in the next section).
     - (c) FreeCAD 1.1.3's index pairing (L9b's wrong solid), or main's nesting sort, which pairs several holes by drawing order.
   - **Recommended: (a).** It's exact and covers tubes and transitions with one bore; (c) gives L9b's wrong solid, and any rule for several holes (b) guesses which hole the user meant to join, which can wait for a real part that needs it.
5. **Point sections.** OCCT takes a point first or last only, as SolidWorks says. **Recommended:** a section that's a single point of its sketch (not construction, no curves but construction) is a point section, allowed first, last, or both, never in a closed loft; anywhere else refused naming it.
6. **Closed.** FreeCAD ignores `Closed` with two profiles and closes a loft that starts at a vertex. **Recommended:** refuse at the gate `closed` with fewer than three sections, and at rebuild a closed loft with a point section, rather than ignore either (S7: a field that changes nothing is refused).
7. **Construction planes.** **Recommended:** open decision 9's (a), before the loft feature, as the plan has it; the loft's kernel step (M6.L2) needs no plane and can go first.
8. **The naming scheme.** As the sweep's decision 8: a scheme of its own, a strict superset of the one before. **Recommended:** one for each feature, as every feature has taken one.
