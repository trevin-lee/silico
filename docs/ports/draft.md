# Draft

The port note for draft: faces of a solid tapered by an angle about a neutral plane, so a moulded or cast part leaves its mould. docs/roadmap/m6-features.md makes it M6's place 4, after hole; the maintainer decided on 2026-12-12 that M6 holds all eight features (its open decision 1), so draft is an M6 step, after the hole dialog (section 8). This is the study CLAUDE.md's *Port behavior, not lines* asks for before the step: what FreeCAD 1.1.3's PartDesign Draft and OCCT's `BRepOffsetAPI_DraftAngle` do, their edge cases observed with values, the fixes in FreeCAD's history, the tests to port, where SolidWorks and Fusion differ, and Silico's design. **It changes the document's format** (a new type), so its section 7.2 is a proposal for the maintainer, and **its decisions are open**, each with a recommendation (*Decisions*, at the end).

## Sources

- **FreeCAD 1.1.3** (tag `1.1.3`, `145529fe74`, the oracle's), read from the maintainer's clone: `src/Mod/PartDesign/App/FeatureDraft.cpp` (FD, 345 lines), `src/Mod/Part/App/TopoShapeExpansion.cpp` (`makeElementDraft`, TSE 4718–4769), `src/Mod/PartDesign/App/FeatureDressUp.cpp` (`getFaces`), and their tests (section 5). Main (`876271d660`) is cited only where it moved on.
- **OCCT 7.9.3** (pinned): `BRepOffsetAPI_DraftAngle`, `Draft_Modification` (`Draft_Modification.cxx`, `Draft_Modification_1.cxx`), and OCCT's own draft tests (`tests/draft/angle`, 113 scripts, and `tests/bugs`). None of Silico's patches touches them.
- **Probes,** on the CI VM (x86-64 Linux), 2026-12-12:
  - `fc_draft.py`, PartDesign `Draft` in FreeCAD 1.1.3 headless (`.pixi/envs/oracle/bin/freecadcmd`, OCCT 7.9.3 without Silico's patches), each base a `Part::Feature` set as the body's `BaseFeature`, `Refine` off;
  - `draftprobe`, a program that links Silico's OCCT alone (7.9.3 with patches 0001 to 0006, the recipe's build, compiled as `check-shell-floor.sh` compiles its reproducer), each case on 100 fresh copies of its input, which reports OCCT's answer, the result's validity, volume, and counts, its history by each of OCCT's three accessors, and whether every copy gave the same bytes (`BinTools`).

  Both programs' source is in this note's pull request. Section 2 has their numbers; every value marked "by hand" was worked independently of both.
- **SolidWorks' Draft and Fusion's Draft,** from their published help, read on 2026-12-12 into docs/ux/solidworks.md (§5, *Draft*) and docs/ux/fusion.md (*Draft*), each line with its page.
- Silico's own: docs/ports/shell.md and docs/ports/hole.md (the two families before it), docs/design/m6.0-patterns.md (a reference that's an origin word or a name, a face's outward normal), docs/design/m2.7-naming.md (N7's one-from-one names), and docs/ports/attacher.md (the origin planes' normals).

## 1. What FreeCAD 1.1.3 does

### `PartDesign::Draft` (FeatureDraft.cpp)

A dress-up feature: `Base` links the base feature and its faces by name.

- **Properties:** `Angle` (1.5°, constrained to −90° up to 90° − `Precision::Angular()` in degrees, `eb886449c2`; 0° to that before), `NeutralPlane` (a link: a datum plane, an origin plane, a sketch since `51f4ad7432`, or a feature's planar face, or an edge when a pull direction is given), `PullDirection` (a link: a datum line, an origin axis since `a539e5e460`, or a feature's straight edge), and `Reversed`.
- **No faces:** the feature is a copy of its base (FD:119–123, `47cc265b4f`).
- **The angle** in radians, negated when `Reversed` (FD:310–313).
- **The pull direction:** the linked line's or edge's direction (FD:129–176); an edge that isn't straight is refused, "Pull direction reference edge must be linear". **With none linked,** it's the neutral plane's normal (FD:304–307).
- **The neutral plane:** a datum plane's base point and normal; an origin plane's or a sketch's placement, its z axis the normal (`Feature::makePlnFromPlane`), so `XZ_Plane`'s normal is −Y (docs/ports/attacher.md); a face's `BRepAdaptor_Surface::Plane()`, the surface's own axis, whichever way the face is oriented in its solid; or an edge with a pull direction, the plane through the edge's start square to the pull, refused unless the edge is square to it within `Precision::Confusion()` *as an angle in radians* (FD:278–283). A face that isn't planar is refused, "Neutral plane reference face must be planar".
- **No neutral plane linked: a guess** from the first face's first edge that gives one: a closed circle's plane, or the plane through a straight edge's middle, square to the line where a plane square to the edge cuts the face (FD:181–232); none found is "No neutral plane specified and none can be guessed". Its fixes are `d763053925`, `1b49a006cd` (#3416, a closed edge that isn't a circle crashed), and `2c13387cef` (#4225, an intersection with no line crashed).
- **The build:** the base's shape with its placement cleared (FD:315–318), its faces resolved by their mapped names (`DressUp::getFaces`: a face that doesn't resolve throws "Invalid Invalid face link", one that isn't a face is skipped with a warning), then `makeElementDraft(base, faces, pull, angle, neutral, Reversed)`.
- **After it:** a null shape is "Resulting shape is null"; more than one solid, while the body forbids compounds, "Result has multiple solids: enable 'Allow Compound' in the active body" (FD:331–336, `883a726d52` and its rewordings); then `getSolid`. A `Standard_Failure` is its own message (FD:341–343). **No validity check.**

### `TopoShape::makeElementDraft` (TopoShapeExpansion.cpp)

Its sixth argument is `bool retry` (TSE 4724). It inits `BRepOffsetAPI_DraftAngle` on the shape and `Add`s each face with the pull, the angle, and the neutral plane, OCCT's `Flag` left true. When an `Add` fails it logs "Failed to add some face for drafting, skip", drops that face, and, **if `retry`,** starts again without it, as often as a face fails; without `retry` it stops adding and builds what it has. Then `Build()` and `makeElementShape(mkDraft, shape, "DFT")`, names from the maker's history (section 3). An empty face list throws "no faces can be used".

**FreeCAD 1.1.3 passes `Reversed` as `retry`** (FD:323). Before `bdba939f9f` (2025-08, "Implement preview for Draft", in 1.1.3) the feature always retried, with "Adding face failed on %s. Omitted" (`40e3fa7a21`, 2012, which gave up `Remove()` for an OCCT bug); since, it retries only when the draft is reversed. The same commit dropped the feature's own check of the build (`if (!mkDraft.IsDone())`, "Failed to create draft"), so a draft OCCT doesn't finish now fails with `makeElementShape`'s `StdFail_NotDone` and an empty message, section 2's "fails, no message". So in 1.1.3, a face OCCT can't draft:

- **with `Reversed` false,** stops the adding, and the build of a maker whose last `Add` failed isn't done: the feature fails, its message empty (section 2, J3);
- **with `Reversed` true,** is dropped, and the feature succeeds with the faces left, its only trace a line in the log.

Main (`876271d660`) still has it. It reads as a slip (the parameter's place, not a choice: nothing in the commit or its tests is about retrying) and is recorded for an upstream issue (decision 6). Silico refuses a face it can't draft either way.

### OCCT's `BRepOffsetAPI_DraftAngle`

A `BRepBuilderAPI_ModifyShape`: `Draft_Modification` gives each drafted face a new surface, each of its edges a new curve, each vertex a new point, and `BRepTools_Modifier` rebuilds the shape with the same topology. Its header: "This algorithm treats planar, cylindrical and conical faces"; "Do not use shapes, which with a draft angle added to a face would modify the topology"; "Any face, which is continuous in tangency with the face to be tapered, will also be tapered".

- **`Add(F, Direction, Angle, NeutralPlane, Flag = true)`.** "Direction indicates the side of NeutralPlane from which matter is removed if Angle is positive or added if Angle is negative." A plane is turned about its line of intersection with the neutral plane (`FindRotation`) so that its outward normal n′ meets the pull D at n′ · D = sin(Angle), **whatever its tilt before**: the angle is absolute, measured from the pull, not added to the face's own slope. A cylinder whose axis is the pull becomes a cone about the same axis, keeping its radius where it crosses the neutral plane; a cone becomes another cone, or a cylinder at angle 0.
- **What `Add` refuses** (`AddDone()` false, `ProblematicShape()` the face, edge, or vertex at fault, `Status()` one of `FaceRecomputation`, `EdgeRecomputation`, `VertexRecomputation`):
  - a face that isn't a plane, a cylinder, or a cone (a sphere, a torus, a B-spline): no new surface;
  - a plane parallel to the neutral plane (no line to turn about), or one for which no turn gives the angle;
  - a cylinder or cone whose axis isn't the pull, or a pull that isn't the neutral plane's normal for one (`Draft_Direction_and_Neutral_Perpendicular`, `Draft_Direction_and_Cylinder_Perpendicular` in OCCT's debug output);
  - an edge shared by more than two faces.
- **What `Add` does that wasn't asked:** each face tangent (G1) to an added face along an edge is added too, and its tangent faces, with the same pull, angle, and plane (`InternalAdd`'s recursion). SolidWorks' *Along Tangent*, always on.
- **What it ignores:** an angle of 1e-4 radians or less (0.0057295779513°) is no draft at all: `Add` returns at once, "POP-DPF : protection", adding nothing and reporting nothing (`BRepOffsetAPI_DraftAngle.cxx`, `Add`).
- **After a failed `Add`,** another `Add` throws `Standard_ConstructionError`, and `Remove` "stumbles on a bug" (FreeCAD's note of 2012); the only way on is a new maker, as FreeCAD's retry does.
- **`Build()`** computes every new edge and vertex (`Perform`); one it can't is `IsDone()` false with the element at fault in `ProblematicShape()`. Then it rebuilds the shape; mends a drafted face with a closed (seam) edge whose other wire's new edges cross the seam (`CorrectWires`: it splits the edges at the crossings and merges the two wires, a change of topology `ModifiedShape` doesn't follow, and a case that does nothing on a face of one wire, such as a cylinder's side); and gives a vertex whose new edges' tolerance grew a new vertex with the larger tolerance (`CorrectVertexTol`).
- **History:** `Generated(F)` gives a drafted face's new face; `Modified(F)` a face that wasn't drafted but was rebuilt (a neighbour whose edges moved); **both answer only for faces**: an edge's or a vertex's `Modified` and `Generated` are always empty. `ModifiedShape(S)` gives the image of any element, a face, an edge, or a vertex, through `CorrectVertexTol`'s new vertices too.
- **What it reports done that isn't:** OCCT's own test grid marks 12 of its 113 draft scripts as known failures, 11 of them for faulty shapes (`TODO OCC22803`, `OCC26426`), and its open bug `OCC28739` ("Draft on face fails") is a faulty result. A drafted shape can be invalid and reported done.

## 2. Edge cases, probed

Every case was run by both programs unless the row says otherwise; each OCCT row on 100 fresh copies, **every one of which gave the same bytes**. OCCT's box numbers its faces x = 0, x = 10, y = 0, y = 10, z = 0, z = 10 as `Face1` to `Face6`. t = tan 5°. "Pull +Z" is the neutral plane `xy`'s normal, the pull FreeCAD takes when none is linked. A row's volume is FreeCAD's and OCCT's alike unless it gives two.

| Case | OCCT 7.9.3 (`draftprobe`) | FreeCAD 1.1.3 (`fc_draft.py`) | By hand | Silico |
|---|---|---|---|---|
| **A.** 10 cube, its four sides, 5°, about `xy`, pull +Z | valid, **835.228361**, 6/12/8, the top 8.250227 a side | the same, about `XY_Plane`; and about the bottom face `Face5` (A2) | each side leans in by z t: ∫₀¹⁰ (10 − 2zt)² dz = **835.2283612755552**; the top 10 − 20t = 8.2502267 | Builds |
| **A′.** A at −5° (FreeCAD: `Reversed`) | valid, **1,185.183015**, the bottom 10, the top 11.749773 | the same; and about `Face5`, `Reversed` (A3) | ∫₀¹⁰ (10 + 2zt)² dz = **1,185.1830153792514** | `reversed`: true |
| **B.** A about the top face (z = 10), pull +Z | valid, **1,185.183015**: the top stays 10, the bottom grows to 11.749773 | the same about `Face6`; `Reversed` (B2) gives 835.228361 | A′'s solid upside down: **1,185.1830153792514** | The top face's outward normal is +Z, its surface's axis too: Silico and FreeCAD agree |
| **A2.** A about the bottom face (z = 0) | (not run: it's A′ or A by the pull, below) | **835.228361**, A's: FreeCAD pulls along the face's *surface* axis, +Z, though the face looks down | Silico's pull is the outward normal, −Z: n′ · (−Z) = sin 5° leans each side out going up, A′'s solid, **1,185.1830153792514**; `reversed` gives A's | The two differ (decision 1): the oracle's harness sets `Reversed` here |
| **C.** A on a cube from z = −5 to 5 (the plane through its middle) | valid, **1,002.551422**, 6/12/8 | the same | ∫₋₅⁵ (10 − 2zt)² dz = 1,000 + 4t² · 250/3 = **1,002.5514220818518** | Builds |
| **P.** A with the plane off the solid: the cube from z = 0 to 10 about z = 20 (OCCT), from z = −20 to −10 about `xy` (FreeCAD, P2) | valid, **1,596.371799**, 6/12/8 | the same | ∫₁₀²⁰ (10 + 2zt)² dz = **1,596.371799447366** | Builds: the plane needn't cross the faces |
| **S.** C's `Face2` alone (the plane through its middle) | valid, **1,000.000000**, `Face2` `Generated` its new face | (not run) | the wedge lost above the plane is the one gained below it: **1,000** | Builds; **its volume doesn't change**, so whether a draft changed anything is read from its history, not its volume (section 7.4) |
| **F.** A's `Face2` alone, 10° | valid, **911.836510**; `Face1` kept, `Face3` to `Face6` `Modified` | the same | 1,000 − 10 · 10 · 10 tan 10° / 2 = **911.8365096457675** | Builds |
| **D.** TestDraft: the top face, 45° about `yz`, pull +X, `Reversed` (OCCT −45°) | valid, **1,500.000000**, 6/12/8 | the same | the top turns about its line on x = 0 to z = 10 + x: 1,000 + 10 · 10 · 10/2 = **1,500** | `reversed`: true. Builds |
| **D2.** D unreversed (OCCT +45°) | **invalid**, 500.000000, 6/12/8, reported done | 500.000000, **`isValid()` false, the feature not failed** | the top turns to z = 10 − x and meets the bottom at x = 10: `Face2` (x = 10) is a line, the solid a 500 wedge with a face of no area | **Refused**, `invalid_result`: FreeCAD 1.1.3 checks no validity (section 1), and TestDraft's fallback lands here |
| **E.** `makeElementDraft`'s test: a unit cube's sides, 225° (FreeCAD: 45°, `Reversed`) | valid, **4.333333** | the same | n′ · Z = sin 225° = sin(−45°): each side leans out by 45°, a frustum 1 to 3 a side and 1 tall, (1 + 9 + 3)/3 = **13/3** | 45°, `reversed`: true |
| **G.** A cylinder r 5, h 10, its side, 5° | valid, **655.986821**, 3/3/2 (a cone, the side `Generated`, the caps `Modified`) | the same | the radius 5 − zt: π ∫₀¹⁰ (5 − zt)² dz = π(250 − 500t + 1000t²/3) = **655.9868209632814** | Builds |
| **G′.** G at −5° (FreeCAD: `Reversed`) | valid, **930.840564** | the same | π(250 + 500t + 1000t²/3) = **930.8405635687136** | `reversed`: true |
| **N.** A cone r 5 to 3, h 10 (513.127 before; its side 11.31° off the pull), its side, 5° | valid, **655.986821**: G's solid | the same; `Reversed` 930.840564 | the angle is from the pull, not added to the side's (decision 3): G's **655.9868209632814** | Builds |
| **T.** A block whose `Face2` already leans 10° (911.836510, F's solid), that face drafted 5° | valid, **956.255668** | the same; at 15°, **866.025404** | the face ends 5° off the pull, F's sum at 5°: 1,000 − 500 tan 5° = **956.255668237038**; at 15°, 1,000 − 500 tan 15° = **866.0254037844386** | Builds: absolute (decision 3) |
| **T2.** T's face drafted 10°, its own angle | valid, 911.836510, **every element kept, nothing `Generated` or `Modified`** | (not run) | unchanged | **Refused**: changes nothing (section 7.4) |
| **H.** A cube with its four vertical edges filleted r 2 (965.663706), **one** flat side listed, 5° | valid, **813.722090**, 10/24/16; **8 faces `Generated`**: the four sides and the four fillets, by tangency | the same; listing all eight (H2) the same | the section, a 10 square with r 2 corners, area A₀ = 84 + 4π and perimeter P₀ = 24 + 4π, shrinks by zt: ∫₀¹⁰ (A₀ − P₀zt + πz²t²) dz = 10A₀ − 50P₀t + (1000/3)πt² = **813.7220902599457** | Builds; every face of the chain drafted (decision 4) |
| **I.** A cube with its four top edges filleted r 2, its four sides, 5° | **`Add` refused** `Face1`: `FaceRecomputation`, the problem `Face3`, a fillet the tangent chain reached (a cylinder across the pull) | fails, no message; `Reversed` (the retry): "no faces can be used" | (a fillet's axis lies across the pull: OCCT drafts no such cylinder) | **Refused**, naming the fillet's face and the listed face that reached it |
| **J.** The top face, 5° about `xy` (parallel to the plane) | **`Add` refused** `Face6`: `FaceRecomputation`, the problem `Face6` | fails, no message | (no line to turn about) | **Refused**, naming it |
| **J2.** The top face and the four sides, `Reversed` | (not run) | **valid, 1,185.183015: A′'s solid, the top dropped**, "Failed to add some face for drafting, skip" in the log | A′'s, the top not drafted | **The retry slip** (section 1): Silico refuses, as J |
| **J3.** J2 unreversed | (not run) | fails, no message | | Refused, as J |
| **K.** A 10 cube with a 4 × 4 square hole through it, the hole's four walls, 5° | valid, **759.803381**, 10/24/16; the outer sides kept | the same | each wall leans so the hole widens by zt a side going up: 1,000 − ∫₀¹⁰ (4 + 2zt)² dz = 1,000 − (160 + 800t + 4000t²/3) = **759.8033808518577** | Builds: a hole widens along the pull |
| **L.** A's sides at 20° and 26° | valid, **448.691973**; **341.712260**, the top 0.245 a side | the same | ∫₀¹⁰ (10 − 2z tan a)² dz: **448.6919733766543**, **341.7122601338183** | Builds |
| **L′.** A's sides at 26.565051° (atan ½, the top shrunk to a point), 27°, 30°, 45°, 89° | **`Build` not done:** `EdgeRecomputation`, the problem `Edge2` (a top edge) | fails, no message (60° and 89.99° too) | at atan ½ the four sides meet in a point at z = 10; past it, below the top | **Refused**, naming the edge: the greatest angle is the part's, not a constant |
| **M.** A's `Face2` alone, 0.0057° (9.948e-5 radians) | valid, **1,000.000000, every element kept**: OCCT's floor, nothing drafted, nothing said | 1,000.000000 | 1,000 − 500 tan(0.0057°) would be 999.950258 | **Refused at the gate** (section 7.3) |
| **M′.** 0.00573° (1.00007e-4 radians), 0.0058° | valid, **999.949996**, **999.949385** | the same | 1,000 − 500 tan a: **999.9499963167636**, **999.9493854515192** | Builds |
| **O.** A sphere's face, 5° | **`Add` refused** `Face1`: `FaceRecomputation` | fails, no message; a cylinder's side with its top rim filleted r 1 (its chain reaching a torus) the same | | **Refused**, naming it: not a plane, cylinder, or cone |
| **Q.** A's sides about `xz`, pull +Y | **`Add` refused** `Face3` (y = 0, parallel to the plane): `FaceRecomputation` | fails, no message | | **Refused**, naming it |
| **R.** A's sides about `xy`, the pull (1, 0, 1)/√2, oblique | valid, **728.669775**, 6/12/8 | (not run: FreeCAD takes it through a datum line) | each side turned until n′ · D = sin 5°: the x = 10 side by −40°, the x = 0 side by 50°, the y sides by asin(√2 sin 5°) = 7.08°; ∫₀¹⁰ (10 − (tan 50° − tan 40°)z)(10 − 2z tan 7.08°) dz = **728.6697746191969** | No oblique pull (decision 1): the sides lean 40° and 50°, not 5° |
| **U.** T's block (its `Face2` leaning 10°), its two y sides, 5°, about that slanted face, the pull its outward normal (cos 10°, 0, sin 10°) | valid, **983.696711**, 6/12/8, the two sides `Generated` | (not run) | the width in y at signed distance s from the slanted face is 10 − 2s tan 5°: 10A − 2 tan 5° · A s̄ = **983.6967111461602** (section 7.7) | Builds: a sloped neutral face |
| **No face** | (not run) | a copy of the base, **1,000** | | **Refused at the gate** |
| **No neutral plane:** A's sides | (not run) | the guess fails here, no message | | `neutral` is required |

**What the table shows:**

- **Every case both ran agrees,** to the digits printed: FreeCAD 1.1.3's draft is OCCT's, whose numbers Silico's patches don't change.
- **Where OCCT refuses, FreeCAD 1.1.3 says nothing:** its `Draft:` line is empty for every refusal but the retry's "no faces can be used", and the failed `Add`'s face is in the log at most. Silico names the element.
- **OCCT reports done what isn't valid** (D2), and FreeCAD keeps it.
- **The angle is from the pull** (N, T); the greatest angle is the part's (L′); the least is OCCT's, silent (M).
- **A face's tangent chain is drafted with it** (H), and a chain that reaches a face OCCT can't draft refuses the face listed (I).
- **Determinism:** every OCCT case, refusals too, gave the same bytes in 100 fresh copies, on one platform (decision 7).

## 3. Topological naming

### What FreeCAD does

`makeElementShape(mkDraft, shape, "DFT")` names the result from the maker's history, as any of its operations. The probe's element map of A (FreeCAD 1.1.3, the 10 cube's four sides drafted), every one of its 26 elements renamed:

- a drafted face, `Generated` from its face: `Face1;:G;DFT;:Hf6d:7,F`;
- a face rebuilt but not drafted (the top and bottom), `Modified`: `Face5;:M;DFT;:Hf6d:7,F`;
- **every edge and vertex named from the faces above it** (`U`): `Edge1` is `#3:1;:U;DFT;:Hf6d:7,E`, `Vertex1` `#5:1;:U2;DFT;:Hf6d:8,V`, since OCCT's `Generated` and `Modified` say nothing of edges and vertices.

G (the cylinder) the same: its side `G`, its caps `M`, its three edges and two vertices `U`. `makeElementDraft`'s C++ test pins 26 such names (section 5). So in FreeCAD every element of a drafted solid takes a new name, a draft inserted upstream renaming every edge a fillet downstream holds, which its element map then has to find again by its history.

### What OCCT's history says

`draftprobe` asked each of OCCT's accessors for every face, edge, and vertex of every case that built (section 2):

| The input's | `Generated` | `Modified` | Kept (the same element in the result) | `ModifiedShape` |
|---|---|---|---|---|
| a drafted face, listed or reached by tangency (A's sides, H's eight faces) | one face, its new one | none | no | that face |
| a face rebuilt but not drafted: a neighbour whose edges moved (A's top and bottom, F's `Face3` to `Face6`) | none | one face | no | that face |
| a face none of whose edges moved (F's `Face1`, K's four outer sides) | none | none | yes | itself |
| an edge or vertex that moved | **none** | **none** | no | its new edge or vertex |
| an edge or vertex that didn't (F's four on `Face1`, K's outer twelve and eight) | none | none | yes | itself |
| everything, at OCCT's floor (M) or where no face changes (T2) | none | none | yes | itself |

**In every case that built, `ModifiedShape` is one to one, kind by kind:** every face, edge, and vertex of the input has an image of its kind in the result, no two the same, and the result has no element that isn't one's image (the probe counts kept, moved, missing, shared, and unimaged for each kind; missing, shared, and unimaged are 0 in all 23). The counts never change (6/12/8 in, 6/12/8 out; 10/24/16; 3/3/2): OCCT's header forbids a draft to change the topology, and none of these does. The one path in OCCT that would, `CorrectWires`' merge of a wire crossing a drafted face's seam (section 1), isn't followed by `ModifiedShape` (it reads only the modifier and `CorrectVertexTol`'s substitutions), so its result would fail the one-to-one check below and be refused; no valid base is known to reach it (a hole's wire across a seam is already a faulty face), and none of the probe's did. And the faces OCCT drafted are exactly those `Generated` gives a face, which is how a draft's history says which faces its tangent chains reached (H: 8 of 10, with one listed).

Silico's history today (`capture_history`, `bridge.cpp`) asks for kept, `Modified`, and `Generated` only: under it a draft's moved edges and vertices would have no history at all, and N7 would name them from their faces, as FreeCAD does. So the kernel's draft reports its history by `ModifiedShape` (section 7.1), and names follow it (section 7.5, decision 5).

## 4. FreeCAD's history

`git log 1.1.3 -- src/Mod/PartDesign/App/FeatureDraft.cpp` gives 58 commits (61 on main, the three after 1.1.3 a gizmo, `6aee8b81c9`, and SPDX and header changes), 16 of whose subjects on main say fix, crash, regression, wrong, or fail. With `makeElementDraft` and the task panel, these change behaviour:

| Commit | What | 1.1.3? | In Silico |
|---|---|---|---|
| `0773311d5b` (2012-11) | The feature: faces, an angle, a neutral plane, a pull direction, `Reversed`; the neutral plane guessed from the first face when none is given | yes | The feature (section 7), the neutral plane always given (decision 1) |
| `d763053925` (2012-11) | The guess's auxiliary plane was a stack object handed to OCCT as a handle | yes | No guess |
| `40e3fa7a21` (2012-12) | `Remove()` of a failed face stumbles on an OCCT bug; a failed face is dropped and the maker rebuilt without it, "Adding face failed on %s. Omitted" | yes | A face that can't be drafted is refused, naming it (decision 6); the kernel never `Add`s after a failure |
| `934c68faa5` (2013-05) | Datum lines and planes as references | yes | Origin planes and faces by name (decision 1) |
| `b67c8bd34d` (2015-06) | "fix a wronly placed NOT": in fact a one-line indentation change, the behaviour the same before and after | yes | Nothing to port |
| `83ce80f133` (2016-05, #2512) | Several faces; the result through `getSolid` | yes | `faces` is a list; one solid |
| `1b49a006cd` (2018-04, #3416) | The guess crashed on a closed edge that isn't a circle | yes | No guess |
| `883a726d52` (2018-04, #3401) | A result of several solids refused (it had kept the first silently) | yes | One solid, or refused (section 7.4) |
| `ecd4038d3a`, `727ba5a17e` (2019) | `Angle` an angle property, clamped to 0° up to 89.99°, old files read | yes | `angle` in degrees, its bounds at the gate (decision 2) |
| `2c13387cef` (2019-12, #4225) | The guess crashed when the auxiliary plane missed the face | yes | No guess |
| `42bf2c8285` (2021-03) | The upper bound 90° − `Precision::Angular()` in degrees, not 89.99° | yes | Below 90° (decision 2) |
| `47cc265b4f` (2023-03) | No faces: a copy of the base | yes | Refused at the gate: a draft drafts at least one face, as a shell removes one |
| `c5ba519470`, `6e9cd051f2` (2024-02) | `makeElementDraft`, names from the maker's history, with its `retry` | yes | Names by `ModifiedShape` (section 3, decision 5) |
| `eb886449c2` (2025-02) | Negative angles, down to −90° | yes | One positive angle with `reversed` (decision 2) |
| `a539e5e460` (2025-02) | An origin axis (`App::Line`) as the pull direction | yes | No pull of its own (decision 1) |
| `bdba939f9f` (2025-08) | The preview: the feature calls `makeElementDraft`, passing `Reversed` as its `retry`, and its own "Failed to create draft" check is gone | yes | The retry slip and the empty messages (section 1, decision 6) |
| `51f4ad7432` (2025-08, #21901) | A sketch as the neutral plane | yes | Not yet: a sketch's plane is an origin plane or a face, which `neutral` takes |
| `6aee8b81c9` (2026-01, #27111) | An interactive gizmo; the computed pull and plane kept for it | main | The dialog's arrows (section 7.8) |

None adds a check of the result: FreeCAD 1.1.3 takes OCCT's draft as it comes, valid or not.

## 5. FreeCAD's tests

| Test (1.1.3) | What | Port |
|---|---|---|
| `TestDraft.testSimpleDraft` (PartDesign) | A 10 mm `AdditiveBox`; its top face drafted 45° about a datum plane on YZ, pulled along a datum line on X, `Reversed`: volume 1500 (if the feature is invalid, it tries again unreversed) | Yes, as `neutral` `yz`, whose normal is +X, the pull it had (decision 1): the top face turns about its line on x = 0 to z = 10 + x, 1000 + 10 · 10 · 10/2 = 1500 by hand; unreversed it turns to z = 10 − x and meets the bottom at x = 10, a 500 wedge OCCT reports done and FreeCAD keeps, though `isValid()` is false (section 2, D2). The fallback isn't ported: unreversed, Silico refuses it as `invalid_result`. Since D7 (section 7.13) it's ported literally too, about a plane offset 0 from `yz`, with the same results |
| `TopoShapeExpansionTest.makeElementDraft` (Part, C++) | A unit cube's four sides, pull +Z, the angle 10π/8 (225°), neutral the XY plane through the origin: volume 4.3333333333 ± 1e-6, 26 element names, its `Edge1` `Face1;:G;DFT;:H1:7,F;:U;DFT;:H1:7,E` | On the kernel (M6.15), at −45° (sin 225° = sin(−45°), and OCCT's turn is the one with n′ · D = sin(Angle): the same faces): every side leans out by 45°, a frustum 1 to 3 a side, 1 tall: (1/3)(1 + 9 + 3) = 13/3. Through the document, 45° `reversed`. The names aren't ported (section 3) |
| `TopoShapeExpansionTest.makeElementDraftTopoShapes` (Part, C++) | Not the same: **all six faces** of a unit cube's faces made a compound (`CreateTwoTopoShapeCubes`, not a solid), the same pull, angle, and plane, `retry` left at its default, true (TopoShape.h:2480). The bottom face lies in the neutral plane and the top is parallel to it; OCCT refuses each, the retry drops both with only a log line each, and the test still asserts 13/3 and 26 names (`Face1` `Face1;:H8,F;:G;DFT;:He:7,F`). FreeCAD's one test of dropping a face | **As a refusal** (decision 6): on the kernel, the compound is `NotOneSolid` before OCCT; on the unit cube's solid, its six faces at −45° are `AddRefused` on `Face5` (the bottom, the first refused in increasing order), and through the document, 45° `reversed`, `kernel_failed` naming it. Its names aren't ported |

OCCT's own `tests/draft/angle` scripts (DRAW's `depouille`) aren't ported: they're OCCT's regression grid, and the 12 it marks as known failures are its debt, not behaviour to copy. Section 2's cases stand in for them, each by hand.

## 6. SolidWorks and Fusion

docs/ux/solidworks.md (§5, *Draft*) and docs/ux/fusion.md (*Draft*) have them, each line with its page. What they settle here:

- **One plane, one pull.** SolidWorks' neutral plane "determine[s] the pull direction": "The Z axis direction of this chosen plane is the direction in which the part ejects from the mold", and its *Direction of Pull* row is the parting line draft's alone. Fusion's *Fixed Plane* draft takes one plane or face for *Pull Direction*. FreeCAD alone takes a pull direction apart from its neutral plane. Silico takes the plane's normal as the pull (decision 1).
- **One angle and a reverse.** SolidWorks' *Draft Angle* is one value "measured perpendicular to the neutral plane", with *Reverse direction* "to slant the draft in the opposite direction"; Fusion's *Angle* and *Flip Pull Direction*. Neither help gives a negative angle, a default, or limits.
- **Tangent faces.** SolidWorks offers *Face Propagation* (None, Along Tangent, All Faces, Inner Faces, Outer Faces), and Fusion's *Tangent Chain* picks tangent faces. OCCT drafts a face's tangent faces whatever is asked, so Silico is *Along Tangent* always (decision 4).
- **Relative or absolute.** Fusion's *Angle Mode* defaults to *Relative*, "relative to the angle of the selected faces"; *Absolute* applies it "from the Pull Direction, regardless of any existing draft on the selected faces". OCCT is absolute, and SolidWorks' angle is "measured perpendicular to the neutral plane", which is absolute too (decision 3).
- **The layout (Fusion):** *Pull Direction* (the plane), *Faces*, *Flip Pull Direction*, *Angle*. Parting lines, two sides, and manipulators wait.

## 7. What Silico does

### 7.1 The kernel

**The request** (M6.15), as dumb as `ThickSolid`, deciding nothing (ARCHITECTURE.md):

```rust
/// `shape`, one solid, its `faces` (numbered from 1 in `TopExp::MapShapes` order, as a
/// fillet's edges) drafted by `angle` (radians) about the plane through `point` square to
/// `normal`, pulled along `pull` (docs/ports/draft.md, §7.1). OCCT's
/// `BRepOffsetAPI_DraftAngle`, each face `Add`ed in increasing order, `Flag` true.
Draft {
    shape: ShapeData,
    faces: Vec<u32>,
    angle: f64,
    point: [f64; 3],
    normal: [f64; 3],
    pull: [f64; 3],
}
```

- **The core resolves the plane:** an origin plane's point is the origin and its normal D6's (+Z, −Y, +X); a face's point and normal are `describe`'s, its outward normal normalized (as `FaceFrame::from_normal` normalizes one: the core holds `describe`'s normals to unit length only to 1e-6, and `check_draft` asks a unit vector), which is the face's surface normal reversed where the face is (M6.3's orientation). The pull is that normal today (decision 1); the field is there so a later `pull` needs no new request. `reversed` negates the angle and leaves the pull the plane's normal, as FreeCAD does (FD:310–313), so OCCT is asked exactly what FreeCAD asks it and the oracle compares like with like. Turning the pull round instead isn't the same request: both ask n′ · D = sin(Angle) of the other sign, but `FindRotation` (Draft_Modification_1.cxx) picks between its two roots by the pull's direction, and the two can pick differently for a face leaning from the neutral plane by less than the angle.
- **Before OCCT** (`check_draft`, which the core runs before sending as the worker does on receiving, the kernel and the fake by one rule, as `check_thick_solid`): no face; a face listed twice; an angle not finite, at OCCT's floor or below (|angle| ≤ 1e-4), or at π/2 or past it (|angle| ≥ π/2); a point not finite or past a kilometre; and a normal or pull not a unit vector, by the rule `FaceFrame::check` holds its axes to. Then, on the shape (`draft_faces`, which the kernel and the fake both start by, giving the faces back in increasing order unless `draft_refusal` refuses them): a shape that isn't one solid and nothing else (`NotOneSolid`), and a face it hasn't (`ElementMissing`). The gate's bounds make these unreachable from a document; they're the worker's own, as every request's are.
- **One maker, no `Add` after a refusal** (section 1): the faces in increasing order, the first refused `Add` ends the request with `DraftAddRefused { face, status, problem }`, `status` OCCT's (`FaceRecomputation`, `EdgeRecomputation`, `VertexRecomputation`) and `problem` the element `ProblematicShape` gives by kind and its number in the input, or none where it isn't the input's. Then `Build`; not done is `DraftBuildRefused { status, problem }`, the same. **A face that comes to a point** (break-it, M6.15): a pointed cone's side, apex up and drafted about its base, is added, and `Build` then crashes (SIGSEGV), at 5°, 26°, 30°, or −5°, as FreeCAD 1.1.3's Draft does (`recompute` killed by the same signal). So Rust finds the faces that come to a point (a degenerated edge, from the shape's topology and edge facts) and hands them to the bridge, which reports the faces the adds reached (`ModifiedFaces()`: the listed faces and their tangent chains) and stops before `Build` if one of them is among those; Rust refuses the lowest such face as `DraftFaceComesToAPoint { face, tip }`, naming its first degenerated edge. Apex down, about its base, OCCT's `Add` throws, an `Occt` refusal of the draft. These steps, the adds, the faces reached and the stop, and the build, are one recipe in `crates/silico-kernel/cpp/draft.h`, which the bridge and the stress test's drafts both include (as `loft.h` is the loft's), each saying in its own words what it reads of the maker; the stress test hands it no pointed face, since none of its drafts reaches one.
- **The result's checks:** one solid, valid (`BRepCheck_Analyzer`, `invalid_result` as every op's), and `ModifiedShape` one to one, kind by kind (section 3): an input element without an image of its kind, two with one, or a result element no input element maps to is `DraftNotOneToOne`, naming the first by kind and number. **The check is Rust's,** a pure function over the reported history and the result's counts (`History::draft_fault`, beside `History::sweep_fault` in `silico-protocol`), run by the core on every reply and by the worker before it replies, the bridge reporting facts only. No probe reached it (section 3), so it's tested on synthetic histories: an element missing, two sharing an image, and a result element unimaged, for each of faces, edges, and vertices; and its words through the fake's `answer_instead`. It is what lets decision 5 keep every name.
- **The history** by `ModifiedShape`: each input face, edge, and vertex kept (the same element) or `Modified` into its image, one from one, at OCCT's first position; and `drafted`, the input faces `Generated` gives a new face, in increasing order: the listed faces and their tangent chains. The core holds `drafted` to the history (`drafted_fault`, on every reply and on every drafted set the rebuild cache reads back): in increasing order, the input's faces, and each one the history modifies, never keeps, since a face drafted is a new face. It isn't held to the faces listed: a listed face OCCT leaves as it was, already at the angle (section 2's T2), is kept and not drafted, so a listed face missing from `drafted` is OCCT's answer, not a fault.
- **A hang** is kept for the session, as a pattern's copies step and a shell keep one.
- **The fake kernel** drafts symbolically: every element kept but the listed faces, each modified into the face of its own number, its bytes saying what drafted it, `drafted` the listed faces alone, and `check_draft`'s refusals by the same rule.

### 7.2 The `draft` type (M6.16): **approved (Fable for the maintainer, 2026-12-13), and built (#679)**

It changes the format (`document-schema.json`, a protected file), so it was the maintainer's to approve, as every type has been: Fable approved it for him on 2026-12-13, logged for his veto, and M6.16 built it (#679). Decisions 1 to 5 shape it; each field below is as they recommend.

```json
{
  "id": "d0000001",
  "type": "draft",
  "v": 1,
  "name": "Draft",
  "base": "p0000001",
  "faces": [
    "p0000001.pad.Face(G s0000001.sketch.Edge.na000001)",
    "p0000001.pad.Face(G s0000001.sketch.Edge.na000002)",
    "p0000001.pad.Face(G s0000001.sketch.Edge.na000003)",
    "p0000001.pad.Face(G s0000001.sketch.Edge.na000004)"
  ],
  "angle": 5,
  "neutral": "xy",
  "reversed": false
}
```

After `id`, `type`, `v`, `name`, and `suppressed` where it's true, it writes these, each required and always written (D6), then `note` and `fingerprint` where it has them:

| Field | What it holds | Rule |
|---|---|---|
| `base` | A feature's ID | The feature whose solid is drafted, consumed as a fillet's or a shell's base is (D2) |
| `faces` | Faces of `base`'s solid, each by its stable name | At least one, none twice, kept in the order written, as a fillet's `edges` and a shell's `faces` are, one to a line (`ITEM_LISTS`), and found when the step runs as they are (M2.8, `references::look_up`): a face renamed upstream is found again, or fails loudly with candidates, never re-pointed. Each is drafted, and so is every face tangent to it, as OCCT drafts them (decision 4). The kernel hands OCCT the faces in increasing order, so their order in the file changes no result |
| `angle` | An angle, in degrees, whole nanodegrees as every angle in the file | Above 1e-4 radians, OCCT's floor (the least taken is 0.005729578°; 0.005729577° is refused, section 7.3), and below 90°. The angle each drafted face makes with the pull, whatever its tilt before (decision 3). The dialog's first value is FreeCAD's 1.5°; the file has no default |
| `neutral` | `xy`, `xz`, `yz`, a construction plane by its ID (section 7.13), or a planar face of `base`'s solid by its stable name | The plane each face turns about where it crosses it, and whose normal is the pull: an origin plane through the origin, its normal as the origin planes' (D6, docs/ports/attacher.md: +Z, −Y, +X), a plane feature as placed, through n·d, its normal its own n, its `reversed` taken (section 7.13), or the face's plane, its normal the face's outward one, exactly as `describe` reports it (decision 1). As a mirror's `plane` is (docs/design/m6.0-patterns.md), one string, not a list, read in the same order: an origin plane's word, then a plane's ID, then a face's name |
| `reversed` | `true` or `false` | Every face leans the other way (sent to OCCT as the angle negated, section 7.1, which for a face leaning from the neutral plane by less than the angle isn't the same as the pull turned round): SolidWorks' *Reverse direction*, Fusion's *Flip Pull Direction* |

**Its sense, in words** (OCCT's: "Direction indicates the side of NeutralPlane from which matter is removed if Angle is positive"): with `reversed` false, each drafted face turns about its line on the neutral plane so that it leans away from the pull's side: the part loses material on the pull's side of the neutral plane and gains it on the other. A block drafted about its bottom, pulled up, narrows upward; a hole through it widens upward. That is a part ejected along the pull.

- **No `pull`:** the pull is the neutral plane's normal, as SolidWorks' and Fusion's (decision 1). FreeCAD's separate `PullDirection`, a pull not square to the plane, is a later field, added without renaming anything.
- **No negative angle:** the sense is `reversed`'s alone, as a pattern's and a pad's are (decision 2).
- **No `propagation`:** tangent faces are always drafted, OCCT's only way (decision 4). A field may come later if Silico builds *None* or *All Faces* itself.
- **`type` and the fields' order** are as a shell's: what is drafted (`base`, `faces`), by how much (`angle`), about what (`neutral`), which way (`reversed`).

### 7.3 The gate's refusals

`invalid_input`, from the text alone, every one at once, each naming the feature and the field:

| Refusal | Parameter | Source |
|---|---|---|
| A `base` that isn't a feature with a solid before this one, or one another feature consumes | `base` | M2's base rules |
| No face | `faces` | FreeCAD's no-face copy (`47cc265b4f`) refused, as a shell's and a fillet's are |
| A face named twice | `faces.N` | as a shell's |
| A name that isn't a face's (an edge's, a vertex's), that doesn't read, that's unstable, or whose feature isn't before this one | `faces.N` | M2.8's stored-name rules |
| An angle of 1e-4 radians or less, in whole nanodegrees 5,729,577 or less, zero and every negative angle among them (0.005729577° is 9.9999983e-5 radians, 0.005729578° is 1.0000000085e-4) | `angle` | OCCT's silent floor (section 1): below it, `Add` drafts nothing and says nothing |
| An angle of 90° or more | `angle` | FreeCAD's bound (`42bf2c8285`); at 90° a face turns to lie across the pull |
| A `neutral` that's neither `xy`, `xz`, nor `yz`, nor an ID, nor an element's name (`x`, `z`, `XY_Plane`, and the like among them); a name of the wrong kind by its own word (an edge, a vertex); an unstable name; a name whose feature isn't before this one | `neutral` | as a mirror's `plane` |
| An ID that isn't a plane feature's (no feature's, the draft's own, a solid's, a sketch's), or is of a plane after the draft | `neutral` | a mirror's `plane`, in the plane reference's words (section 7.13) |
| A `neutral` face that's among `faces` | `neutral` | a face drafted about its own plane: OCCT refuses it as parallel (section 2's J) |

```json
{"code": "invalid_input", "message": "draft angle must be above 1e-4 radians (0.005729578°) and below 90°, got 0", "feature": "d0000001", "elements": [], "elements_total": 0, "parameter": "angle", "cause": null, "suggestion": "give the draft an angle between 0.005729578° and 90°; to lean the faces the other way, set reversed", "candidates": [], "ranking": [], "advice": null}
```

```json
{"code": "invalid_input", "message": "draft d0000001 drafts no face", "feature": "d0000001", "elements": [], "elements_total": 0, "parameter": "faces", "cause": null, "suggestion": "name at least one face of p0000001's solid to draft, as query or elements gives it", "candidates": [], "ranking": [], "advice": null}
```

Each message is a proposal; the codes, parameters, and elements are the design.

### 7.4 The rebuild's refusals

The step resolves its references, then asks the kernel. Each refusal names the feature; the elements are the base's names, never OCCT's numbers:

| Refusal | Code | Parameter | Elements | Source |
|---|---|---|---|---|
| A face or the neutral face not found in the base's solid | `reference_broken`, with candidates | `faces.N`, `neutral` | the name | M2.8, as a fillet's and a shell's |
| A `neutral` face that isn't planar | `invalid_input` | `neutral` | the name | FreeCAD's "Neutral plane reference face must be planar" |
| A `neutral` face with no outside (internal or external) | `invalid_input` | `neutral` | the name | as a pattern's `along` (docs/design/m6.0-patterns.md, decision 3) |
| A `neutral` face, or a `neutral` plane feature, whose point lies past a kilometre from the origin on an axis | `invalid_input` | `neutral` | a face's name; none for a plane | `check_draft` takes no point further out; a plane may lie √3 · 1e6 mm out (section 7.13) |
| A `neutral` plane feature not placed | blocked on the plane | | | as a mirror about one (docs/ports/construction-planes.md, section 7.4) |
| `Add` refused (section 2's I, J, O, Q) | `kernel_failed` | `faces.N` of the face whose `Add` failed | that face; and the problem element where it's another (I's fillet, reached by tangency), by its name in the base's solid | OCCT's status, worded below |
| `Build` refused (L′) | `kernel_failed` | `angle` | the problem element, by its name | |
| Every face kept: nothing drafted (T2) | `kernel_failed` | `angle` | the listed faces | a draft that changes nothing, as a shell's and a sweep's are refused; read from `drafted`, never the volume (S keeps it) |
| Not one solid | `kernel_failed` | none | none | as a shell's |
| The result invalid (D2) | `invalid_result` | none | none | every op's |
| `ModifiedShape` not one to one | `kernel_failed` | none | the base's element at fault | decision 5 |

**The words of OCCT's refusals.** OCCT gives a status and an element, not a reason, so the core says what it can tell from the element as `describe` gives it, and no more:

- the face isn't a plane, a cylinder, or a cone: "can't be drafted: OCCT drafts only planes, cylinders, and cones";
- a plane parallel to the neutral plane: "lies parallel to the neutral plane, so there's no line to turn it about";
- a cylinder or cone whose axis isn't the pull: "is a cylinder (or cone) whose axis isn't the pull";
- a face reached by tangency: "is tangent to `faces.N`, and a draft drafts a face's tangent faces with it (decision 4)", then its own reason;
- otherwise, and for `Build`: "OCCT couldn't recompute it (`EdgeRecomputation`)": at a large angle, faces that meet before their ends, as L′'s four sides meet at atan ½.

```json
{"code": "kernel_failed", "message": "the draft can't draft p0000001.pad.Face(G s0000001.sketch.Edge.na000001): f0000001.fillet.Face(G p0000001.pad.Edge(…)) is tangent to it, and is a cylinder whose axis isn't the pull", "feature": "d0000001", "elements": ["p0000001.pad.Face(G s0000001.sketch.Edge.na000001)", "f0000001.fillet.Face(G p0000001.pad.Edge(…))"], "elements_total": 2, "parameter": "faces.0", "cause": "BRepOffsetAPI_DraftAngle::Add: FaceRecomputation", "suggestion": "draft the faces before the fillet that joins them to faces across the pull, or leave this face out", "candidates": [], "ranking": [], "advice": null}
```

```json
{"code": "kernel_failed", "message": "the draft can't make p0000001's sides 30° off the pull: OCCT couldn't recompute p0000001.pad.Edge(…) (EdgeRecomputation), where faces meet before their ends", "feature": "d0000001", "elements": ["p0000001.pad.Edge(…)"], "elements_total": 1, "parameter": "angle", "cause": "BRepOffsetAPI_DraftAngle::Build: EdgeRecomputation", "suggestion": "make the angle smaller: drafted faces that would meet across the part, or shrink a face to nothing, can't be built", "candidates": [], "ranking": [], "advice": null}
```

```json
{"code": "kernel_failed", "message": "the draft changes nothing: p0000001.pad.Face(G s0000001.sketch.Edge.na000002) already makes 10° with the pull", "feature": "d0000001", "elements": ["p0000001.pad.Face(G s0000001.sketch.Edge.na000002)"], "elements_total": 1, "parameter": "angle", "cause": null, "suggestion": "the draft angle is measured from the pull, not added to the face's own: give the angle the face should end at", "candidates": [], "ranking": [], "advice": null}
```

The elided names (`…`) are a proposal's; the codes, parameters, and elements are the design. The kernel says which listed face's `Add` failed and which element OCCT blames; where the two differ, the blamed face is one the listed face's tangent chain reached, and both are named.

### 7.5 Names

Under decision 5(a):

- **Every face, edge, and vertex of the drafted solid keeps its base's name.** The kernel reports each as kept or modified one from one into its image (section 7.1), and a draft's step bites its input (an `OpCode::Draft` whose input is `Outside` at every stage, as a fillet's and a shell's are), so N7's collapse leaves every name as it was. A fillet on a drafted block's top edge, a sketch on a drafted side, a pattern's direction along a drafted edge: each holds through the draft being added, removed, or changed, and a draft inserted before them renames nothing.
- **No new word:** no name a draft gives contains `draft`, so documents of every scheme name alike and no naming scheme is added. **FreeCAD's form differs from FreeCAD's names here:** it writes every element the draft moved as modified, `;:M;DFT`, from the op code N7 keeps beside a collapsed name, where FreeCAD writes `G` for a drafted face and names every moved edge and vertex `U` from its faces (section 3). So `naming/freecad.rs`'s "without tags the two forms agree" gains an exception for drafts (M6.16), and the C++ test's 26 names stay unported (section 5).
- **What a reference then means:** a drafted face is the face it was, tilted: a sketch on it follows the tilt, as a sketch on a face SolidWorks drafts does.
- **Under 5(b),** the names would be FreeCAD's (section 3): a drafted face `d0000001.draft.Face(G …)`, every moved edge and vertex `U` of its faces, a type word and scheme 9, and a draft added upstream would break, loudly, every reference to an element it moved.

### 7.6 Timeline edits, suppression, and patterns

- **Timeline edits and suppression:** a draft is a child of its base, as a fillet and a shell are: moved, removed, or suppressed with the rules a dress-up has (M5.1, M5.0's `suppress_feature`). Its `neutral` face, when it's a name, is a stored name like its `faces` (`Operation::stored_names` gains `faces.N` and `neutral`), so `move_feature`'s lineage rule reads both.
- **The step's key** holds its base's naming key and each face and the neutral plane as written, as a shell's (`Step::Dress`), and its values as the document writes them; a neutral plane feature's n and d as placed, too, by their bits (section 7.13).
- **A neutral plane feature:** the draft is the plane's child, as a mirror about it is: the plane isn't removed or moved after the draft while the draft names it, and suppressing it suppresses the draft (section 7.13).
- **Patterns:** a draft isn't an original a pattern copies (`copies.features` takes the features `Made::copyable` takes: pads, pockets, revolves, grooves, helices, helix cuts, sweeps, sweep cuts, holes, lofts, and loft cuts; dress-ups are refused, naming them, as fillets are: open decision 3 of the plan). A whole-solid pattern or mirror (`copies: solid`) of a drafted solid copies it as any solid, its copies `S`-named.

### 7.7 Tests and hand values

Each value by hand, from section 2 (t = tan 5°):

| Case | Value |
|---|---|
| A, the 10 cube's sides, 5°, about `xy` | 835.2283612755552 (and the top face's side 10 − 20t = 8.25022673) |
| A′, `reversed` | 1,185.1830153792514 |
| A about the bottom face, by its name (outward −Z) | 1,185.1830153792514; `reversed`, 835.2283612755552 |
| B, about the top face | 1,185.1830153792514 |
| C, the plane through the middle | 1,002.5514220818518 |
| P, the plane off the solid (10 below it) | 1,596.371799447366 |
| S, the middle plane, one face | 1,000, and the face drafted (the history's `drafted`) |
| F, one face, 10° | 911.8365096457675 |
| D, TestDraft, `reversed` | 1,500; unreversed, refused `invalid_result` |
| E, the unit cube's sides, 45°, `reversed` (the C++ test's 225°) | 13/3 |
| G, the cylinder's side; `reversed` | 655.9868209632814; 930.8405635687136 |
| N, the cone's side (absolute) | 655.9868209632814 |
| T, a face already at 10°, 5°; 15° | 956.255668237038; 866.0254037844386 |
| H, a rounded rectangle block, one side listed | 813.7220902599457, 8 faces drafted |
| K, the square hole's walls | 759.8033808518577 |
| L, 20° and 26° | 448.6919733766543; 341.7122601338183 |
| M′, 0.00573° (5,730,000 nd), one face | 999.9499963167636 |

**Refusals,** each with its code, parameter, and elements: J (the face parallel to the plane), J2 (the top listed with the four sides, `reversed`: refused, not dropped as FreeCAD 1.1.3 drops it), `makeElementDraftTopoShapes`' six faces (section 5), Q, O (the sphere), I (the chain reaching a fillet across the pull), L′ at 27° and 45°, T2 (nothing changes), D2 (invalid), and the gate's (section 7.3): the floor at 5,729,577 nd refused and 5,729,578 nd taken; **a negative angle refused,** −5° and −5,729,578 nd, `reversed` false or true (the sense is `reversed`'s alone, decision 2, though the kernel's own check takes a negative angle, as `reversed` sends one); the top, 89,999,999,999 nd taken and 90° refused.

**Face order:** a draft listing the cube's top and bottom (both parallel to `xy`), in either order, names the same one, the bottom (`Face5`, first as the kernel sorts them).

**Names, by where they point, not only that they resolve** (A is symmetric, so a volume alone can't tell its four top edges apart): on F (one side, `Face2` at x = 10, drafted), a fillet on that side's top edge, made after the draft, keeps its edge when the draft's angle changes and when the draft is removed, its volume and centre of mass by hand at each: the fillet takes material from x = 10's side, so the centre of mass moves toward x = 0 (with the draft removed and r 1, every edge of the cube removes 10(1 − π/4) and gives 997.853982, so the whole centre of mass pins the edge: (4.989727, 5, 4.989727) on x = 10's top edge, where x = 0's top edge gives (5.010273, 5, 4.989727), x = 10's bottom edge (4.989727, 5, 5.010273), and its vertical edge at y = 0 (4.989727, 5.010273, 5); drafted at 10°, t = tan 10°, the top edge's faces meet at 100°, so the fillet removes 10(cot 50° − 2π/9) = 1.409679, **910.426830**, where the drafted face's bottom edge (80°) gives 908.645620 and an edge between square faces with square ends (1 − π/4) times its length; changed to 5°, the edge's faces meet at 95° and it gives 1,000 − 500 tan 5° − 10(cot 47.5° − 17π/72) = 954.510006; and x̄ and z̄ fall below F's own 5(1000 − 1000t + 1000t²/3)/(1000 − 500t) = 4.573390 and (5000 − 10000t/3)/(1000 − 500t) = 4.838854); a sketch on the drafted side follows its tilt, its plane's normal n′ with n′ · D = sin(angle), 90° − angle from the pull; and the drafted solid's element names are its base's, every one, each name's element checked by `describe` against its base's: an unmoved face the same plane; a drafted face square to the pull, its normal n′ = cos(angle) n + sin(angle) D to 1e-9 a component (n its base face's outward normal, so n′ · D = sin(angle), 90° − angle from the pull), and its plane through the face's line on the neutral plane (A's x = 10 side through (10, y, 0)), so two drafted faces' images swapped are caught though both lean alike; a drafted cylinder (G, and H's four fillets) a cone on the same axis line, its radius where it crosses the neutral plane the cylinder's and its half-angle the draft's; each moved edge's start, end, and middle, and each moved vertex, at its place by hand.

**A sloped neutral face:** F's solid (its `Face2` leaning 10°), its two y sides drafted 5° about that slanted face, whose outward normal n₀ = (cos 10°, 0, sin 10°) is the pull. Each side turns about its line on the slanted face, so the solid's width in y at signed distance s from it (negative inside) is 10 − 2s tan 5°, and the volume is 10A − 2 tan 5° · A s̄, A = 100 − 50 tan 10° = 91.183651 the xz profile's area and s̄ = −4.503910 its centroid's (4.573390, 4.838854) distance from the face: **983.696711**, OCCT's too (section 2's U), its centre of mass (4.462714, 5, 4.827155) from the profile's first and second moments (x̄ = (10 ∫x − 2 tan 5° ∫x s)/V over the profile, and z̄ alike). It fails a core that rounds `describe`'s normal to an axis, and it's an oracle case (FreeCAD's value at M6.16).

**The oracle** (`tests/oracle/drafts.silico`, M6.16): A, A′, C, F, G, H, K, N, T, the sloped neutral face, and A about the bottom face (FreeCAD's `Reversed` set where its surface axis and Silico's outward normal differ), with FreeCAD's PartDesign `Draft`, `Refine = False`.

**Determinism:** section 2's built cases, and a refusal, in the stress test (decision 7); the same bytes from two workers and the pool (M6.15).

### 7.8 The dialog

M6.17, after the prototype's Draft is drawn and approved (the maintainer's rule of 2026-11-01). The layout is Fusion's *Fixed Plane* draft (docs/ux/fusion.md, *Draft*): *Pull Direction* (the neutral plane: an origin plane picked in the browser; a construction plane, by its row in the browser or in the canvas, written by its bare ID; or a planar face in the canvas, written by its stable name), *Faces* (picked in the canvas), *Flip Pull Direction* (`reversed`), and *Angle*. The pull's arrow is drawn on the plane from `describe`'s normal, as a pad's arrows are. Since OCCT drafts a face's tangent chain whatever is picked (decision 4), the dialog marks the faces the preview drafted that weren't picked, from the step's history. *Type*, *Angle Mode*, *Draft Sides*, and *Tangent Chain*'s box aren't drawn until Silico builds what they choose (section 7.9).

### 7.9 Not in this family

Each is a later form or field, additive, which a reader of today refuses (M2.1's D5): a pull of its own, not square to the neutral plane (FreeCAD's `PullDirection`, decision 1); a neutral plane that's a sketch or an edge (a construction plane isn't among them: by Fable's ruling for the maintainer on the prototype's D7, 2026-12-13, `neutral` takes a construction plane's bare ID, built by the draft's own step before M6.17's dialog, section 7.13); *Relative* angles (decision 3); SolidWorks' *None*, *All Faces*, *Inner Faces*, and *Outer Faces* (decision 4); two-sided and symmetric drafts (Fusion's *Draft Sides*); parting line and step drafts; a draft in an extrude (SolidWorks' "draft while extruding", FreeCAD's `Part::Extrusion` taper, a pad's own field if it comes); DraftXpert and draft analysis.

### 7.10 Protected files the steps touch

None is touched by this note. The steps would touch, each for the maintainer's OK in its own pull request:

- **M6.14:** `tests/determinism/stress-reference.json`, by addition only (the new cases' entries), and `tests/determinism/stress.cpp` (not protected); every earlier entry byte for byte.
- **M6.16:**
  - `crates/silico-core/tests/contract/document-schema.json`: the `draft` type, by addition;
  - `crates/silico-core/tests/contract/commands/add_feature.json` and `remove_feature.json`, the snapshots of the document's types their schemas hold: `draft`, by addition;
  - `crates/silico-mcp/tests/contract/tools.json`, as `add_feature`'s and `remove_feature`'s schemas grow;
  - `tests/oracle/drafts.silico`, new, and `tests/determinism/oracle-reference.json`'s entries for it, by addition.

  No naming scheme changes (decision 5(a)): no `naming-scheme-9.silico`, no `naming` line in `tests/golden/`, no `NamingScheme` enum. Under decision 5(b) all of those would change, as shell's scheme 7 changed them.
- **The `draft` read (section 7.11),** by addition only: `crates/silico-core/tests/contract/commands/draft.json` and `commands/examples/draft/`, new; `draft` in `status.json`'s and `cancel.json`'s lists of reads, and its tool in `crates/silico-mcp/tests/contract/tools.json` with those lists' copies. Each list's last word before `draft` gains a comma; no other byte changes, and no error or warning code is added.

- **D7 (section 7.13),** by addition only, as Fable approved: `document-schema.json`'s `neutral` gains a plane's ID beside its other forms, and so do `add_feature.json`'s and `remove_feature.json`'s copies of it and `tools.json`'s; `tests/oracle/drafts.silico` gains its cases, and `oracle-reference.json` their entries.

### 7.11 The drafted-set read (as built)

Decision 4's condition: since OCCT drafts a listed face's tangent chain, a client can read which faces a draft changed. **The step keeps its set:** a draft step's result (`Built`) holds the kernel's `drafted`, the faces given a new surface, tangent ones included, numbered in its base's face order, and `Model::drafted` reads it from the feature's built step. **The cache keeps it too** (`silico cache 12`): an entry holds the step's drafted faces beside its history, and one whose set isn't increasing, holds a face 0 or past its input's faces, or a face its history doesn't modify (`silico_protocol::drafted_fault`, the check the kernel's reply passes), or comes without a history is a miss, the draft made again. **The read,** `draft` (`command::draft`, `{session, model, draft}`), asks no worker: it gives the draft's `angle` and `reversed` as stored, its `neutral` plane as the rebuild sent it (an origin plane's point, the origin, and normal; a plane feature's point nearest the origin, n·d, and its own n made a unit (section 7.13); a face's point and outward unit normal from its base's `describe`), null where that can't be resolved, and `faces`, every listed or drafted face in its base's face order, each by its name and its `state`: `named` (listed and drafted), `tangent` (drafted, not listed), or `unchanged` (listed and given no new surface: section 2's T2, a face already at the angle, among others that change), null where the draft didn't build. A name is its base's (section 7.5), so it's the drafted solid's too. Its refusals are `pattern`'s (a feature not in the document, not a draft, or suppressed), and a failed or blocked draft answers with its problems. H's (section 7.7) reads its eight side faces, the listed one `named` and the other seven `tangent`, top and bottom absent (`crates/silico-kernel/tests/draft_read.rs`).

### 7.12 The feature, as built (M6.16)

- **A neutral face's normal:** the core makes `describe`'s outward normal exactly a unit and sends it as the plane's normal and the pull. One further than 1e-6 from unit length never reaches the draft: `describe`'s own reply check refuses it first, as the worker's fault (`protocol_error`, "the kernel worker sent a description it can't have", its cause naming the face's normal). That is the same tolerance as `FaceFrame::from_normal`'s, which a sketch on that face would meet, but the words are the reply check's, not from_normal's as the plan's row had it. On the fake, the oblique n₀ = (cos 10°, 0, sin 10°) at 1 ± 1e-7 is drafted with a unit normal along n₀, and at 1 ± 1.1e-6 is refused so (`draft_rebuild.rs`).
- **A face gone:** a face whose sketch line is replaced is `reference_broken` with no candidates, since no face of the base is made from it. A slot pocketed through the 20 × 10 block's x = 20 side cuts it in two, and then the side's name is `reference_broken` with its two pieces as the candidates, each named from it (`draft_documents.rs`). The x = 0 side gives x̄ 10.217091 at h = 10 and 10.324373 at h = 15.
- **The oracle** (`tests/oracle/drafts.silico`, protected, approved by addition, with its `oracle-reference.json` entries; `crates/silico-oracle/tests/draft_oracle.rs`): each draft is built by FreeCAD 1.1.3's `PartDesign::Draft` with `Refine = False` and no `PullDirection`. Its faces, and a neutral face, are found in FreeCAD's build of its base by their geometry. `Reversed` is Silico's `reversed`, turned round where FreeCAD's neutral face's surface axis points into the solid (decision 1). There are 30 cases, each with its volume, and where it applies its area, counts, box, and centre, by hand. Every one agrees: A, A′, A about its bottom face (A′'s solid; FreeCAD's `Reversed` set), C, F, T at 5° and 15° (each on an F of its own, since a solid is used once, so F is a case three more times), the sloped neutral face, G and G′, N, H (its rounded square sketched with lines and arcs, since fillets aren't cases), and K, and their seeds.
- **Found by `/break-it`, and worded:** two coplanar faces joined by an edge (a fuse left unrefined, or a pad flush with a face) are a seam OCCT's draft can't turn faces across at any angle; FreeCAD's `Refine` would have made them one face, Silico's draft doesn't refine. The core finds the seam from the kernel's refusal (its blamed edge, or, when it blames none, an edge of a listed face between two faces of one plane, its faces described a batch of `DESCRIBE_BATCH` at a time, each batch asked once, and a face of a batch that failed, for one face the kernel can't describe, asked alone, once; a hang, of a batch or of a face alone, ends the search) and says so, naming the edge and both faces, with the kernel's words as the cause. A neutral face whose plane's point lies past a kilometre on an axis is refused before the kernel as `invalid_input` on `neutral`, since `check_draft` takes no point further out; the step and the `draft` read resolve a neutral face by one function (`draft::neutral_face`), so the read never gives a plane the step refused. And an OCCT exception in the draft (`Refusal::Occt`) is worded as the draft's, naming its faces, not left in the kernel's words (`adversarial_draft.rs`, `adversarial_draft_documents.rs`).
- **N about x, not z:** a cone turned about z from a profile on `xz`, as FreeCAD's Revolution builds it, has its axis at (0, 2.2e-16, 1), from `XZ_Plane`'s placement. OCCT's `Add` refuses its side drafted 5° about `XY_Plane`. FreeCAD fails with no message, though `Reversed` (−5°) builds G′'s 930.840564. Silico's own `xz` frame is exact and builds it. The oracle's N is therefore turned about x from a profile on `xy`, where both axes are exact, and drafted about `yz`: 655.986821, as by hand.

### 7.13 A construction plane as the neutral plane (D7)

Fable's ruling D7 (2026-12-13) makes a construction plane (docs/ports/construction-planes.md) a third form of `neutral`, by its bare ID: `"neutral": "w0000001"`. FreeCAD's Draft takes a `PartDesign::Plane` as its neutral plane (FeatureDraft.cpp:235), as its base point and normal, `MapReversed` included, with no turn for a face's axis.

- **The type:** `neutral` is a plane reference, the type a mirror's `plane` and a plane's `method.from` are (`PlaneReference`), read in its order: `xy`, `xz`, `yz`, then a feature's ID, then a face's name. No `v` changes and no naming scheme is added: a document of today reads as it did, and a draft about a plane renames nothing (section 7.5).
- **The gate:** an ID that isn't a plane feature's, or is of a plane after the draft, is refused on `neutral` in the plane reference's words, as a mirror's `plane` is; this replaces section 7.3's earlier "not a feature" refusal of any ID.
- **What it means:** the plane as placed, through its point nearest the origin, n·d, its normal n, the plane's own `reversed` taken (it turns n and d round: the same plane, pulled the other way). Unlike a mirror's, the side matters, since n is the pull. The draft's `reversed` still only negates the angle. On the fake: a plane offset 5 from `xy` is drafted about (0, 0, 5) pulled +Z, and reversed about (0, 0, 5) pulled −Z (`draft_rebuild.rs`).
- **Rounds:** the draft is among a plane's users (`Operation::planes`), so it waits for the plane to be placed, and is blocked on one that isn't, as a mirror about it is; it's the plane's child in removal, moves, and suppression.
- **The key:** a draft about a plane holds the plane's n and d by their bits after the neutral plane as written, so a plane that moves is another step, and one renamed, or made another way to the same place, is the same step. An origin plane's draft and a face's hold what they held, byte for byte (`dress_digest`, its digests pinned by hand).
- **The reach:** a plane may lie √3 · 1e6 mm out, as a sketch plane may, but `check_draft` takes a point within 1e6 on each axis: a plane whose n·d lies past that is refused before the kernel as `invalid_input` on `neutral`, as a far neutral face is. FreeCAD has no such bound, and a plane whose n·d is past it may still pass within a kilometre on each axis elsewhere: a divergence kept on purpose, as for a far neutral face, since only parts a kilometre out meet it and the kernel's draft takes the plane through one point. The step and the `draft` read resolve it by one function (`draft::plane_neutral`), which makes the plane's normal exactly a unit, as a neutral face's is and as FreeCAD's `gp_Dir` makes a datum's: an angled plane's normal was a unit only to its rounding, and a chain of them drifted past what `check_draft` takes (found by `/break-it`, `adversarial_draft_plane.rs`). Since M6's review (R8-H) the plane is placed with its normal a unit (construction-planes.md, section 7.3), for a mirror and a sketch as for a draft; the draft still makes it one again, so the normal it sends for a plane placed as before is the one it sent before, under the same key (which holds the placed normal).
- **The oracle:** `tests/oracle/drafts.silico` gains a cube's sides drafted about a plane offset from `xy`, reversed or not, and the draft reversed, each built by FreeCAD's Draft about a datum plane, by addition, as Fable approved.

### 7.14 Residuals, recorded

Each is a branch or a result no test reaches, kept on purpose:

- **A listed face reaching a pointed face only by tangency** (the bridge's stop, `refusal_of`'s tangent half): no input found reaches it. Every common tangent partner of a cone (a sphere) is refused at `Add`, and a frustum fused under a tangent cone is refused at `Build` (`EdgeRecomputation`); the listed half is tested.
- **`ResultNotOneSolid` and `DraftNotOneToOne` on the real kernel:** no input found reaches either (the break-it's 1,404 drafts, and the stress test's), since OCCT's draft remakes one solid's faces in place. Both are tested on synthetic histories and through the fake's `answer_instead`.
- **The seam search's early return once superseded** (`plane` asking nothing after a description was superseded): it saves requests only. The fake supersedes each later request at once, so the step's outcome is the same with it or without it, and no test can tell.
- **The seam search's supersession** (a description superseded supersedes the step): no test reaches it, since a newer generation would have to arrive between the draft's refusal and the search's description. A step superseded there belongs to a run that's superseded too, so its outcome is never published.
- **The seam search's faces asked alone after a batch is refused:** each is asked once, so a base of a thousand faces that the kernel refuses to describe as a batch, for one face it can't, may ask up to a thousand descriptions. It runs only after the draft has failed, a hang ends it, and halving the batch instead would save requests without changing the outcome; it is left as it is until a real part makes it slow.

## 8. The steps

The maintainer's call of 2026-12-12 puts draft in M6, after the hole dialog (M6.13). These rows are proposed in the plan's form (docs/roadmap/m6-features.md, *Steps*), for the later pull request that merges every new feature's rows into it; this one doesn't edit the plan. Each is one branch and one PR. M6.14 touches the stress test alone and can start once this note's decision 7 is taken; M6.16 waits for the maintainer's word on section 7.2.

| Step | Needs | Builds | Done when |
|---|---|---|---|
| M6.14 Draft in the stress test | This note (decision 7) | **Stress cases** for `BRepOffsetAPI_DraftAngle` added to `tests/determinism/stress.cpp`: a box's sides about a plane at, below, and through them; a cylinder's side; a cone; a block with filleted vertical edges, one side listed (the tangent chain); a square hole's walls; and two refusals (a sphere, a face parallel to the plane), each its volume, counts, validity, and status. **The reference** re-recorded by addition only, with the maintainer's OK (it's protected). **An OCCT patch,** if a case differs between runs or platforms: the order fixed where it isn't, its header naming an upstream issue or PR, as the policy asks | **Determinism:** `pixi run stress` byte-identical over its 10 runs and between macOS ARM and Linux x86, every earlier entry unchanged. **The probe's cases** in the stress test agree with section 2's volumes by hand |
| M6.15 The draft in the kernel | M6.14 | **The request** (section 7.1): `Op::Draft { shape, faces, angle, point, normal, pull }`, as dumb as `ThickSolid`: the faces numbered in `TopExp::MapShapes` order and handed over in increasing order, the angle in radians, the neutral plane a point and a unit normal, the pull a unit vector. One `BRepOffsetAPI_DraftAngle`, a face `Add`ed at a time, no `Add` after a refusal. **Its refusals as data:** before OCCT (`check_draft`, run by the core before sending as the worker does on receiving: no face, a face twice, a face the shape hasn't, an angle at OCCT's floor or past 90°, a pull not a unit vector, a shape not one solid); OCCT's (`Add` or `Build` refused, its status by name and its problem element by kind and number); and the result's (not one solid, invalid, an image not an element of its own). **Its history** by `ModifiedShape`, every face, edge, and vertex (decision 5), and each face's new surface or not (which faces were drafted, tangent ones included). **The fake kernel** gets a symbolic draft | **Hand values,** on the kernel: section 2's rows by name, each volume and count by hand (the frustum's 835.228361; 13/3, `makeElementDraft`'s test, at −45°; the rounded rectangle's 813.722090; the cylinder's 655.986821; the hole's 759.803381; the mid-plane face, volume 1,000 and drafted). **Refusals as data, none a crash:** the sphere's face, the face parallel to the plane, the top-filleted block's, each element named by number and kind. **`check_draft`'s table,** run on the kernel and the fake alike: the angle at 1e-4 and −1e-4 refused and the next value past each taken, at π/2 and −π/2 refused and the next value inside each taken, NaN and infinities refused; a normal and a pull each NaN or infinite refused, at 1 ± `UNIT_SLACK` in length taken and the next value past refused (`check_unit`'s bound, not the core's looser 1e-6), and an oblique unit vector taken; a point not finite refused, at a kilometre taken and past it refused; no face, a face twice, faces 0 and one past the shape's count (`ElementMissing`) refused and the last face taken; a compound, and one solid with a loose face, edge, or vertex beside it (`NotOneSolid`); and the order of the refusals, as `thick_solid_refusal`'s test has it. **History:** every row of section 3's table, each image checked by `describe` against its input (an unmoved face the same plane; a drafted face square to the pull, its normal n′ = cos(angle) n + sin(angle) D and its plane through the face's line on the neutral plane, so swapped images among A's or H's drafted faces fail; a drafted cylinder a cone on its axis line, its radius at the neutral plane the cylinder's and its half-angle the draft's; each moved edge's ends and middle and each moved vertex at its place by hand), not by its number alone; and `History::draft_fault`'s synthetic histories (section 7.1). **Determinism:** two workers and the pool give the same bytes |
| M6.16 The draft feature | M6.15, section 7.2 approved (a schema change) | **The type:** `draft`, as section 7.2 designs it and the maintainer approves: `base`, `faces` by stable name, `angle`, `neutral`, `reversed`, read, written in canonical form, outlined, and checked by the gate (section 7.3). **Rebuilt** on the kernel's draft, each face and a neutral face found as a fillet's edges are, the neutral plane resolved in the core (an origin plane's normal, or the face's outward normal from `describe`), the pull its normal and the angle negated by `reversed`, as FreeCAD's; the kernel's refusals worded as the draft's (section 7.4). **Names** by `ModifiedShape`, every one kept (decision 5), so no naming scheme. **The oracle:** `tests/oracle/drafts.silico`, FreeCAD 1.1.3's PartDesign `Draft` with `Refine = False`, the harness setting `Reversed` where FreeCAD's face axis and Silico's outward normal differ | **The plan's value through the document:** a 10 mm cube's four sides drafted 5° about `xy` give 835.228361. **TestDraft:** its top face, 45° about `yz`, `reversed`, gives 1,500; unreversed it's refused as `invalid_result` (OCCT's 500 has a face of no area). **References,** each checked by its centre of mass as well as its volume: a 20 × 10 rectangle on `xy` padded 10, its side at x = 20 drafted 5° by name about `xy`, gives 2,000 − 500 tan 5° = 1,956.255668 with x̄ = 9.782909 (the side at x = 0 would give the same volume and x̄ = 10.217091); with the pad's length changed to 15 the side is found again, 3,000 − 1,125 tan 5° = 2,901.575254, x̄ = 9.675627 (x = 0's, 10.324373), and `reference_broken` with candidates once the face is gone; a fillet on F's drafted side's top edge survives the draft's angle changing, and the draft's removal (section 7.7). **Refusals:** each of sections 7.3 and 7.4, with its code, parameter, and elements. **The sloped neutral face** (section 7.7) through the document: 983.696711 and its centre of mass. **A neutral face's normal normalized:** on the fake, a face described with section 7.7's oblique n₀ = (cos 10°, 0, sin 10°) at length 1 + 1e-7 and at 1 − 1e-7 is drafted with a unit normal and pull in the same direction as n₀, and one past 1e-6 off unit length on either side is refused in `FaceFrame::from_normal`'s words. **The oracle cases** match FreeCAD |
| M6.17 The draft dialog | M6.16, the prototype's Draft approved | **Fusion's Draft** (docs/ux/fusion.md, *Draft*), with SolidWorks' behaviour: *Pull Direction* the neutral plane (an origin plane in the browser, a construction plane by its row or in the canvas, by its bare ID, or a planar face in the canvas, by stable name), its arrow drawn from `describe`'s normal and flipped by *Flip Pull Direction* into `reversed`; *Faces* picked in the canvas, the tangent faces OCCT will draft with them shown (decision 4); *Angle*, 1.5° its first value | **OK** writes exactly what the typed `add_feature` would. **An unstable face** is refused, saying why. **Edit Feature** opens on the stored plane, faces, and angle, with *Faces* active (Fusion's). **Cancel** restores the text byte for byte |

## Decisions

Each is open, with a recommendation, for the maintainer, or for Fable under his standing brief. Decisions 1 to 5 shape the `draft` type, a schema change, so they go to the maintainer with section 7.2; decisions 6 and 7 are the step's.

1. **The neutral plane and the pull** (section 7.2).
   - Options:
     - (a) `neutral` alone, an origin plane or a planar face by name, its normal the pull (an origin plane's as D6 has it; a face's outward normal, as `describe` reports it and a pattern's `along` takes it), and `reversed`.
     - (b) The plan's: `neutral` and a `pull` of its own, taken as a pattern's `along` is (`x`, `y`, `z`, a straight edge, or a planar face), and `reversed`.
     - (c) FreeCAD's: (b), the pull optional (the plane's normal when absent), and the neutral plane optional, guessed from the first face.
   - **Recommended: (a).** SolidWorks' neutral plane draft has no pull of its own ("The Z axis direction of this chosen plane is the direction in which the part ejects from the mold"), and Fusion's *Fixed Plane* takes one plane for its *Pull Direction*: both make the pull the plane's normal. A pull not square to the plane is FreeCAD's alone, and OCCT then turns each face about a line whose angle to the pull isn't the one asked (section 2's R: asked for 5°, the sides lean 40° and 50°), which no dialog explains. A separate `pull` can be added later without renaming anything. (c)'s guess is three of FreeCAD's crash fixes (`d763053925`, `1b49a006cd`, `2c13387cef`) and depends on which face is listed first. A face's sense is its outward normal, not FreeCAD's surface axis (section 2: the box's bottom face, whose surface axis is +Z, pulls −Z in Silico), so the oracle's harness sets FreeCAD's `Reversed` where the two differ, as M6.4's does for a pattern's face direction.
2. **The angle's sign.**
   - Options:
     - (a) One angle above OCCT's floor and below 90°, the sense in `reversed`.
     - (b) FreeCAD's since `eb886449c2`: a signed angle from −90° to 90°, and `Reversed` besides.
   - **Recommended: (a).** It's SolidWorks' (*Draft Angle* and *Reverse direction*) and Fusion's (*Angle* and *Flip Pull Direction*), and how a pattern's extent and a pad's length take their sense in Silico. (b) gives two spellings of every draft, a negative angle with `reversed` and a positive one without, which `diff` would show as different documents of one part. The floor is OCCT's, exactly: below 1e-4 radians its `Add` drafts nothing and says nothing, so the gate refuses what OCCT would silently ignore.
3. **Absolute or relative.** OCCT sets each face at the angle from the pull, whatever its tilt before (section 2: a face already 10° off the pull, drafted 5°, ends 5° off it, gaining material). Fusion's default is *Relative*, the angle added to the face's own.
   - Options:
     - (a) Absolute, OCCT's and SolidWorks' ("measured perpendicular to the neutral plane"), the only mode.
     - (b) Relative, the core adding each face's tilt to the angle before asking OCCT, one `Add` per face, a tangent chain at its first face's.
     - (c) Both, an `angle_mode` field.
   - **Recommended: (a).** It's what OCCT builds and what SolidWorks measures, and FreeCAD's the same. For faces square to the neutral plane (a pad's sides, the common case) the two modes agree. (b) puts geometry the kernel computes into the core, and is ill-defined on a tangent chain whose faces lean differently. A face already at the angle is unchanged, so a draft of only such faces is refused as changing nothing (section 7.4). (c) can come later as a field.
4. **Tangent faces.** OCCT drafts every face tangent to a listed one, and theirs, whatever is asked.
   - Options:
     - (a) Accept it: `faces` names what the user picked, OCCT drafts its tangent chain, and the step's history says which faces were drafted, for the dialog to show.
     - (b) Refuse a draft whose tangent chain reaches a face not listed, naming it, so the file lists every face that changes.
     - (c) Build SolidWorks' *None* by splitting the solid at tangent edges first.
   - **Recommended: (a).** It's SolidWorks' *Along Tangent* and Fusion's *Tangent Chain* checked, the useful case (a rounded rectangle's sides and fillets, section 2), and every drafted face is named by its history either way. (b) makes the file longer than the user's intent and breaks when a fillet is added upstream. (c) changes the topology OCCT's draft must keep.
5. **Names** (section 3, section 7.5).
   - Options:
     - (a) Every element's image by `ModifiedShape`, so each face, edge, and vertex is modified one from one and keeps its name (N7): a draft renames nothing, and the kernel refuses a result in which an image isn't one element of its own.
     - (b) OCCT's `Generated` and `Modified`, as FreeCAD names them: a drafted face generated from its face (`d0000001.draft.Face(G …)`), its edges and vertices, which those accessors leave out, named from their faces (`U`); a type word `draft` and naming scheme 9.
   - **Recommended: (a).** A draft is a modifier: OCCT's header forbids it to change the topology, and `ModifiedShape` maps every element to its image. A fillet on a drafted block's top edge, or a sketch on a drafted side, then survives the draft being added, removed, or changed, as SolidWorks' references do. (b) renames every drafted face and every edge around it at each draft inserted upstream, which is what N7 exists to stop. (a) needs no new word: no name a draft gives contains `draft`, so no scheme bump, unless the kernel's check finds an image shared or missing, where the step is refused rather than named another way.
6. **A face OCCT can't draft** (section 1, FreeCAD's retry).
   - Options:
     - (a) Refuse the draft, naming the face (or the edge or vertex) OCCT names, by its name in the base's solid, with why where the core can tell it (not a plane, cylinder, or cone; parallel to the neutral plane; an axis off the pull).
     - (b) FreeCAD's: drop it and draft the rest (1.1.3 does so only when `Reversed`).
   - **Recommended: (a),** CLAUDE.md's rule: a feature built on a partial reading of the user's intent is silently different from what was asked (N6 for fillets). Separately, FreeCAD 1.1.3's `Reversed`-as-`retry` slip, and the empty message the same commit left a draft OCCT doesn't finish, are worth an upstream issue, drafted for the maintainer to post (it isn't Silico's to file).
7. **Determinism.** Draft is in neither the 605-case stress test nor any OCCT patch. `Draft_Modification` keeps its faces, edges, and vertices in indexed maps (in the order added), and `BRepTools_Modifier` is the stress test's already (`BRepBuilderAPI_Transform` with a copy); the maps hashed by address are `CorrectWires`' (`BRepOffsetAPI_DraftAngle.cxx` 290–294, 461, 763, 809), which only a seam crossed by another wire reaches (section 1), no known valid base. What's unproven is the rest of the draft's own geometry (`FindRotation`, its intersections, `Perform`) across platforms: OCCT's own grid marks two draft scripts, `G8` and `K7`, as failing on Linux and Windows and not on macOS (`TODO OCC22803 Linux Windows`). **Taken (M6.14):** the stress test holds 102 drafts after its 605 cases (`tests/determinism/README.md`): section 2's probes and E6, each checked by hand (`check-draft-hand.py`: volume, centre, and box); 44 random drafts; `G8` and `K7` themselves, as their DRAW scripts build them (both report done and invalid, as OCCT's suite says); and 24 harder random ones (sides past the angle where faces meet, curved booleans), every one bit-identical over 10 runs on macOS ARM and Linux x86, so no patch was needed.
   - Options:
     - (a) Before the kernel step merges, add draft cases to the stress test (planes, a cylinder, a tangent chain of fillets, a cone, a hole's walls, and refusals), the reference re-recorded by addition with the maintainer's OK, and an OCCT patch if any case differs between runs or platforms.
     - (b) Rely on section 2's probe (100 fresh copies each, one platform) and the kernel step's two-worker test.
   - **Recommended: (a).** Invariant 5 is the reason Silico builds OCCT its own way, and every other operation it uses is in the stress test. Section 2's copies agree on Linux, one platform; OCCT's G8 and K7 say its drafts have differed between platforms before.
