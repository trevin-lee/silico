# Shell

The port note for shell (docs/roadmap/m6-features.md, place 2, M6.8 to M6.11), written before M6.8 as CLAUDE.md's *Port behavior, not lines* and the plan's *Study* require. FreeCAD calls it Thickness; SolidWorks and Fusion call it Shell, and so does Silico.

## Sources

- **FreeCAD 1.1.3** (tag `1.1.3`, `145529fe74`, the oracle's): `src/Mod/PartDesign/App/FeatureThickness.cpp` (186 lines), `src/Mod/Part/App/TopoShapeExpansion.cpp` (`makeElementThickSolid`), `src/Mod/Part/App/PartFeatures.cpp` (`Part::Thickness`), `src/Mod/PartDesign/App/Feature.cpp` (`getSolid`), and their tests (§5). Main (`876271d660` and later) is cited only where it moved on.
- **OCCT 7.9.3** (pinned), with Silico's patches: `BRepOffsetAPI_MakeThickSolid`, `BRepOffset_MakeOffset`, `BRepOffset_MakeLoops`.
- **OCCT pull requests #1600 and #1718, and issue #1717**, read through GitHub's API on 2026-12-03 (§0).
- **Probes** on Silico's deterministic OCCT (7.9.3 with patches 0001 to 0005, the recipe's build) on the CI VM, x86-64 Linux, 2026-12-03, by two programs that link OCCT alone: `shellprobe` (the reproducer from #1600's comment, 100 fresh copies a process) and `thickprobe` (each case of §2). M6.8 (#636) keeps the first as an OCCT build check (`third_party/occt/scripts/check-shell-floor.sh`), M6.9's tests take the second's cases through the kernel, and both programs' source is in this note's pull request (#637); §0's intersection-join results, and §2's two rows of §0's block, are `shellprobe` with its join argument (the source in #637 has it), run by this note's review (#637) at 1e-3 and 1e-7, and FreeCAD 1.1.3's `Part.Shape.makeThickness` on the same block, run by the review with `freecadcmd`, gives the same.
- **SolidWorks' Shell and Fusion's Shell,** from their published help, written into docs/ux/solidworks.md (§5, *Shell*) and docs/ux/fusion.md (*Shell*) with each source.

## 0. Silico's debt: patch 0001 and a blind hole's floor (open decision 8)

Patch 0001 is OCCT PR #1600, backported to 7.9.3: `BRepOffset_MakeOffset::BuildOffsetByArc` visits the arc join's offset faces in the order they were bound, not in the order of a map hashed by their addresses. Without it an arc-join offset's faces, and the last bits of its volume, change from run to run (ARCHITECTURE.md, *Deterministic kernel*). It is what makes Silico's offsets deterministic, and it brought a regression.

**The regression** (eliasaronson, [#1600's comment of 2026-10-14](https://github.com/Open-Cascade-SAS/OCCT/pull/1600#issuecomment-6161368612)). A 57.5 × 40 × 27.5 block with two blind holes ⌀1.5, 40 deep along x (floors at x = 11.25, the holes' axes at (y, z) = (5, 16.25) and (10, 21.25)), shelled by `MakeThickSolidByJoin` with the arc join, tolerance 1e-3, removing a hole's floor:

| Removed, thickness | Stock OCCT (the comment's runs) | 7.9.3 with 0001, Silico's build, 3 processes × 100 copies |
|---|---|---|
| floor of hole 2, −1.95 | 18 in 200 invalid | 300 of 300 invalid, volume 106,997.78 |
| floor of hole 1, −1.95 | 19 in 200 | 300 of 300 invalid |
| floor of hole 2, −0.6 | 23 in 200 | 300 of 300 invalid |
| floor of hole 2, −0.3 | 9 in 100 | 300 of 300 invalid |
| floor of hole 2, −1.95, vertical edges r 3 | 3 in 100 | 300 of 300 invalid |
| both floors, −1.95 and −0.6 | (#1717: 10 and 21 in 80) | 300 of 300 invalid |
| both floors and the top, −1.95 | (#1717: 80 in 80, inside out) | 300 of 300 **valid, volume −15,413.26** |
| hole 2's floor and the top, −1.95 | 0 | 300 of 300 valid, 15,446.31 |
| the top alone, −1.95, and with r 3 | 0 | 300 of 300 valid, 15,479.36 and 15,291.08 |

Every run of one case gave the same bytes (the result's `BinTools` dump hashed): 0001 makes the failure deterministic, as it was meant to make everything. The invalid results are the solid with its offset skin turned inside out, so their volume is the block's plus the cavity's (63,108.63 + 43,889.15 = 106,997.78) where it should be the difference. Two things follow:

- **OCCT's validity check doesn't catch every one.** Both floors with the top removed come back *valid* with a negative volume: the whole solid inside out. Silico's kernel refuses a result whose volume is well below none as inside out (`amount_of`, as for booleans), and the shell's step must too (§7).
- **FreeCAD 1.1.3 hides that case and not the others.** Its PartDesign takes every feature's solid through `Feature::getSolid`, which turns a closed solid outward (`fixSolidOrientation`, `BRepLib::OrientClosedSolid`). That fixes a solid inside out as a whole, but not one whose skin alone is reversed: the probe's oriented results stay invalid at 106,997.78.

**The cause,** as the comment and #1717 give it, and as the probe agrees: `BRepOffset_MakeLoops::BuildOnContext` builds the pieces of a removed face (a cap) on the reversed face, which agrees with the offset faces where the cap is trimmed inside its boundary (a box's top) but not where the offset faces extend it beyond its boundary (a hole's floor, extended to the offset wall's radius, 0.75 + 1.95). `MakeShells` hands the faces to `BRepTools_Quilt`, which keeps the orientation of the face that starts a shell. Before 0001 the order of those faces followed memory addresses, so one copy in ten started with the cap; with 0001 it is fixed, and for this input fixed on the cap.

**Upstream has moved since the plan was written:**

- [#1600's comment](https://github.com/Open-Cascade-SAS/OCCT/pull/1600#issuecomment-6161368612) (eliasaronson, 2026-10-14) posted a fix in `MakeShells`: quilt the caps' images after the offset faces, so the offset faces decide the orientation (Fix A below).
- The PR's author ([2026-10-30](https://github.com/Open-Cascade-SAS/OCCT/pull/1600#issuecomment-6534597214)) took a different fix: orient each cap's pieces against the offset faces in `BuildOnContext`, crediting eliasaronson as co-author, and didn't take the reordering: "With the split oriented correctly, every row of your table is valid without it."
- On [2026-11-08](https://github.com/Open-Cascade-SAS/OCCT/pull/1600#issuecomment-6721506170) the PR was split: #1600 now holds the order of the arc join's faces alone (0001's change), and [#1718](https://github.com/Open-Cascade-SAS/OCCT/pull/1718) the `BRepOffset_MakeLoops` change and three blind-hole tests, fixing issue [#1717](https://github.com/Open-Cascade-SAS/OCCT/issues/1717). "#1718 should land first": #1600 alone makes the case fail every time. Both are open (2026-12-03).

**The probe of each fix** on Silico's 7.9.3 with 0001 (3 processes × 100 copies of each case, each the same bytes in every copy and process):

| Case | Fix A: the comment's `MakeShells` reordering, folded into 0001 | Fix B: #1718, backported to 7.9.3 | By hand |
|---|---|---|---|
| floor of hole 2, −1.95 | valid, 19,219.479597 | valid, 19,219.479597 | 19,219.479597 |
| floor of hole 1, −1.95 | valid, 19,219.479597 | valid, 19,219.479597 | 19,219.479597 |
| floor of hole 2, −0.6 | valid, 6,111.874950 | valid, 6,111.874950 | 6,111.874950 |
| floor of hole 2, −0.3 | valid, 3,078.524431 | valid, 3,078.524431 | 3,078.524431 |
| floor of hole 2, −1.95, vertical edges r 3 | valid, 19,029.358679 | valid, 19,029.358679 | not worked: the corners' fillets |
| both floors, −1.95 | valid, 19,186.430545 | valid, 19,186.430545 | 19,186.430545 |
| both floors, −0.6 | valid, 6,109.029876 | valid, 6,109.029876 | 6,109.029876 |
| both floors and the top, −1.95 | valid, 15,413.258545 | valid, 15,413.258545 | 15,413.258545 |
| hole 2's floor and the top, −1.95 | valid, 15,446.307597, **other bytes than 0001's** | valid, 15,446.307597, 0001's bytes | 15,446.307597 |
| the top alone, −1.95, and with r 3 | valid, 15,479.356648 and 15,291.081199, 0001's bytes | the same | 15,479.356648 |

Each was run at the comment's tolerance, 1e-3, and again at FreeCAD's, 1e-7, which Silico passes (§1): the same verdicts and volumes at both, 0001 failing every row it fails above, and each fix passing every row, in every copy and every process.

**Every row above is the arc join's.** With the intersection join (the review's probe of this note, on 0001 alone and with Fix B, 20 to 100 copies each) OCCT reports a blind hole's floor shelled away as done and gives back a valid solid that is **the input unchanged**: 63,108.628331 (63,250 − 2π · 0.75² · 40) and its 10 faces, no face offset, for hole 2's floor at −1.95 and at −0.6, hole 1's, and both floors; with both floors and the top it isn't done (`UnknownError`); the top alone is right (15,502.577166 = 13,811.772 + 538.2π by hand). Patch 0001 touches only the arc join, so stock OCCT, and so FreeCAD 1.1.3's Thickness with `Join = Intersection`, returns its base here without a word. Neither fix changes it (Fix A wasn't probed with this join). Silico refuses it as no face offset (§7), worded for neither cause alone.

**The volumes by hand.** The wall is everything of the block within the thickness t of a face kept. Its cavity is the block shrunk by t on every side (on five where the top is removed, so it opens there), less the material t around each hole. Around a hole whose floor is kept, that is the hole's Minkowski sum with a ball of radius t, from the cavity's wall to past the floor: a cylinder of radius r + t (r = 0.75) and length 40 − t, and an end, by Pappus, of 2π(r²t/2 + πt²r/4 + t³/3). Around a hole whose floor is removed it is an annulus from r to r + t, of the same length, ending flat at the floor, and the hole's last t through the wall joins the cavity. For hole 2's floor at t = 1.95:

V = 63,250 − 53.6 · 36.1 · 23.6 + π(2.7² · 38.05) + 2π(0.28125 · 1.95 + 0.71296875π + 2.471625) + π(2.7² − 0.75²) · 38.05 − π · 0.75² · 40 − π · 0.75² · 1.95 = 17,584.944 + 515.809125π + 1.4259375π² = 19,219.479597.

Each other row is the same sum with its own t and set of floors (and, with the top removed, the cavity 27.5 − t tall). Every one agrees with the probes' volumes to the six decimals they print.

M6.8's first stress runs (two runs each, on the CI VM) found **neither fix moves any of the 605 stress entries**: the stress test's 55 shells remove one face of a box or a cylinder, a cap already trimmed inside its boundary, and whose place among the roots neither fix changes.

**So what decides between them is policy** (decision 1), not geometry: both pass every probe and move no stress entry. They differ in reach. Fix A reorders the faces of a thick solid whose caps aren't already last among the roots (the floor-and-top case's bytes changed, the top alone's didn't); Fix B changes only a cap whose pieces run with the offset faces, and so only results that were wrong.

## 1. What FreeCAD 1.1.3 does

### `PartDesign::Thickness` (FeatureThickness.cpp)

A dress-up feature: `Base` links the base feature and its faces by name.

- **Properties:** `Value` (1 mm), `Mode` (Skin, Pipe, RectoVerso; Skin by default), `Join` (Arc or Intersection; Arc by default), `Reversed` ("Apply the thickness towards the solids interior", true by default since `2f5e6ef85c`), `Intersection` (false).
- **No faces listed:** the feature is a copy of its base, placed as its base (`de6038ff9b`). It isn't hollowed: FreeCAD has no closed hollow shell, where SolidWorks makes one (docs/ux/solidworks.md, §5, *Shell*).
- **A face that doesn't resolve:** "Invalid face reference". A face in no solid is warned about and dropped.
- **Several solids:** each solid is thickened with the faces of it listed, in solid order, and the results fused. A solid with no face listed reaches `makeElementThickSolid` with an empty list, which throws a `NullShapeException`, not a `Standard_Failure`, so the catch below misses it: a multi-solid body whose solids aren't all opened fails its recompute with "Null input shape".
- **The thickness:** −`Value` when `Reversed` (inward), +`Value` otherwise; at or under 2 × `Precision::Confusion()` (2e-7 mm) it's a copy of the base, nothing thickened. The tolerance passed to OCCT is `Precision::Confusion()`, 1e-7.
- **The join:** index 1, Intersection, is passed to OCCT as `GeomAbs_Intersection` (2): "we do not offer tangent join type".
- **The call:** `makeElementThickSolid(faces, thickness, 1e-7, Intersection, false, Mode, join)`. A `Standard_Failure` is "Failed to make thick solid".
- **No check of the result.** `IsDone` isn't asked (an undone maker's `Shape()` throws `StdFail_NotDone`, caught as above), nor is validity. The result goes through refine (when on) and `getSolid`, which takes the first solid and turns it outward (`fixSolidOrientation`, §0).
- **The placement** is cleared before the call (`de6038ff9b`): "makeThickSolid apparently requires the placement to be empty". Main (`d8d85f05ff`, issue 5829, 2026-09) thickens in the base's local coordinates instead, its transform set to identity and the placement restored after, since a rotated base failed: not in 1.1.3. Silico's shapes carry no feature placement, but a translated primitive is a located shape, and so are a polar pattern's copies, turned by their location, which the pattern's fuse keeps on their faces. A translation changes nothing (§2's translated cube); a turn does: M6.10's review found a solid whose corners three fillets meet at, a copy of it turned by a polar pattern, refused by OCCT's offset (`BadNormalsOnGeometry`) where the same solid placed where it lies is shelled, and FreeCAD 1.1.3's `makeThickness` of the rotated copy fused fails alike ("command not done"), its main's fix (clearing the feature's own placement) reaching no location on a sub-shape. So the kernel gives OCCT a shape some location turns with every location taken into its geometry (`ShapeUpgrade_RemoveLocations`, its elements numbered as the shape's, their counts checked), and one only moved, or not placed, as it came (§2).

### `TopoShape::makeElementThickSolid` (TopoShapeExpansion.cpp)

- A join other than arc or intersection becomes intersection.
- A null shape, an empty face list, a null face, or a face the shape doesn't hold throws (the last a `CADKernelError`, "face does not belong to the shape").
- An offset of at most 2 · tol returns the shape itself.
- `BRepOffsetAPI_MakeThickSolid::MakeThickSolidByJoin(shape, faces, offset, tol, mode, intersection, selfInter, join)`, `RemoveIntEdges` left false, then `makeElementShape(mkThick, shape, "THK")`: names from the maker's `Modified` and `Generated` (§3).

### `Part::Thickness` (PartFeatures.cpp)

The Part workbench's: one solid exactly ("Source shape is not single solid", `a1bf6277f1`), faces that are faces ("Invalid face selection"), `Value` signed as OCCT takes it (negative inward), and `Intersection` and `SelfIntersection` passed through. No refine, no orientation fix.

### OCCT's `BRepOffsetAPI_MakeThickSolid::MakeThickSolidByJoin`

`BRepOffset_MakeOffset` in thick-solid mode: each face not removed is offset by the thickness (negative toward the material); where offset faces part (a convex edge offset outward, a concave one inward) the arc join puts a tube on the edge and a sphere on the vertex, and the intersection join extends the neighbours until they meet; the offset faces are trimmed against each other; each removed face is rebuilt as a cap, its piece between the original wall and the offset one; and the original faces, the offset ones, and the caps are quilted into a shell, then a solid.

- **Its parameters:** `Mode` (Skin; Pipe; RectoVerso, which OCCT declares and doesn't build, and which FreeCAD's main builds itself from two skins, `f4a9a68df2`, not in 1.1.3); `Intersection` (compute the offset faces' intersections globally, not only between neighbours); `SelfInter` ("not implemented", OCCT's own header); `Join` (arc or intersection; tangent is a 2D option); `RemoveIntEdges`.
- **What it refuses, as data:** `BRepOffset_MakeOffset::Error()`, one of `NoError` (which a maker that isn't done can still report, §2's sphere), `UnknownError`, `BadNormalsOnGeometry`, `C0Geometry`, `NullOffset`, `NotConnectedShell`, `CannotTrimEdges`, `CannotFuseVertices`, `CannotExtentEdge`, `UserBreak`, and `MixedConnectivity`. `NbOF < NbF` (fewer faces than the input's plus the caps) is `UnknownError`. **It names no face:** `GetBadShape` exists and is only ever cleared in 7.9.3, and `CheckInputData` finds a face with bad normals or C0 geometry without keeping it.
- **What it reports done that isn't:** an invalid solid, or a valid one inside out (§0); a thickness past a face's curvature (§2).
- **History:** `Modified(F)` gives a removed face's cap (reversed); `Generated(F)` a kept face's offset face; `Generated(E)` and `Generated(V)` what an edge or a vertex became in the offset skin (an edge, or for the arc join a tube's face; a vertex, or a sphere's face). `IsDeleted` isn't asked (Silico never asks it, docs/ports/history.md). §3 has the cube's history, entry by entry.

## 2. Edge cases, probed

On Silico's OCCT, 7.9.3 with patches 0001 to 0005, the tolerance FreeCAD's 1e-7, Skin mode, no `Intersection`. OCCT's box numbers its faces x = 0, x = 20, y = 0, y = 20, z = 0, z = 20 (Face1 to Face6); its cylinder the side, the top, the bottom.

Each row is OCCT's answer: done or not, and its error status; then BRepCheck's verdict, the volume, and the face, edge, and vertex counts. "By hand" is the volume the shell should have.

| Case | OCCT | By hand | What Silico must do |
|---|---|---|---|
| 20 cube, top removed, −2, arc (M6.9's) | valid, 3,392, 11/24/16 | 8,000 − 16 · 16 · 18 = 3,392 | Build it |
| the same, intersection | valid, 3,392, 11/24/16 | 3,392: inward, the cube's every edge is convex, so the offset faces meet and no join is chosen | Build it |
| 20 cube, top removed, +2, intersection (M6.9's) | valid, 4,672, 11/24/16 | 24 · 24 · 22 − 8,000 = 4,672 | Build it |
| 20 cube, top removed, +2, arc | valid, 4,519.409985, 23/48/28 | five slabs 2 thick (4,000), eight quarter tubes r 2, 20 long (160π), four eighth balls (16π/3): 4,000 + 496π/3 = 4,519.409985 | Build it |
| 20 cube, top and bottom removed, −2 | valid, 2,880, 10/24/16 | 8,000 − 16 · 16 · 20 = 2,880 | Build it |
| 20 cube, translated (a located shape), top removed, −2 | valid, 3,392 | 3,392 | Build it: a translation doesn't reach FreeCAD's issue 5829 |
| 20 cube centred on z, its bottom and side edges filleted r 3, and a polar pattern's copy of it turned 90° about y, fused; the top removed, −1 and −2, arc (M6.10's review) | located: not done, `BadNormalsOnGeometry`; its locations taken into its geometry: valid, 2,940.908460 and 5,506.695948 | FreeCAD 1.1.3, the copy baked (`transformShape(m, True)`): the same; the copy located: "command not done" | Build it: the kernel takes a turning location into the geometry before OCCT's offset (§1, *The placement*) |
| 10 cube, `Face1`, −1, arc (TestThickness) | valid, 424, 11/24/16 | 1,000 − 9 · 8 · 8 = 424 | Build it |
| 1 × 2 × 3 box, `Face1`, +0.25, intersection (PartFeatures) | valid, 4.9375, area 42.5, 11/24/16 | §5 | Build it |
| unit cube, `Face1` and `Face2`, +0.1, arc (TopoShapeExpansion) | valid, area 9.491150384, 14/36/24 | 8.8 + 0.22π = 9.491150384 (§5) | Build it |
| cylinder r 5, 10 tall, top removed, −4 | valid, 766.548607, 5/6/4 | 250π − π · 1² · 6 = 244π = 766.548607 | Build it |
| **no face removed,** 20 cube, −2 | valid, **4,096, 6/12/8**: the cube offset inward, not hollowed | (SolidWorks: a closed hollow, 8,000 − 4,096 = 3,904) | Refuse: OCCT's thick solid of no face isn't SolidWorks' hollow (decision 4) |
| no face removed, 20 cube, +2 | valid, **−13,587.49**, 26/48/24: the offset turned inside out | | Refuse, as above; inside out besides |
| **every face removed,** 20 cube, −2 | valid, **8,000, 6/12/8**: the cube unchanged | | Refuse before OCCT: nothing is left to offset |
| 20 cube, top removed, **−10** (the walls meet) | **invalid,** 6,666.67, two shells | | Refuse as an invalid result |
| 20 cube, top removed, −9.9 | valid, 7,999.596 | 8,000 − 0.2 · 0.2 · 10.1 = 7,999.596 | Build it |
| 20 cube, top removed, **−11** (past the middle) | valid, **8,000, 6/12/8**: the cube unchanged, the top `Modified` into itself, no face offset | | Refuse: no face was offset |
| 20 cube, top removed, −20 | not done, `UnknownError` | | Refuse, with the status |
| 20 cube, top removed, −1e-6 (Silico's 1 nm resolution) | **invalid,** 0.002 | about 1e-6 · 2,000 | Refuse as an invalid result |
| 20 cube, top removed, +1e-6 | threw `StdFail_NotDone`, "gce_MakePln::Value() - no result" | | Refuse with OCCT's words |
| 20 cube, top removed, 0 | not done, `NullOffset` | | Refused before OCCT: a thickness is above 0 |
| 20 cube, top removed, −2, **tangent join** | valid, **8,000**: unchanged | | Not offered (FreeCAD's rule) |
| cylinder r 5, top removed, **−5** (to the axis) | threw `Standard_ConstructionError` (no words) | | Refuse with OCCT's error |
| cylinder r 5, top removed, **−6** (past the axis; M6.9's refusal) | **valid, 772.831793,** 5/6/4: the side's offset is a cylinder r 1, **4 from the side, not 6**, and the floor's at 6 | none: the thickness passes the side's curvature | Refuse, naming the side: its offset isn't the thickness from it (§7). OCCT's verdict and FreeCAD's both pass it |
| the same, intersection | the same | | The same |
| cylinder r 5, top removed, +6, arc | valid, 4,827.821584 | everything within 6 of the cylinder below its top: a cylinder r 11 (1,210π), the bottom slab (150π), and a quarter torus on the bottom edge, by Pappus 2π(5 + 8/π) · 9π = 144π + 90π²; less the cylinder's 250π: 1,254π + 90π² = 4,827.821584 | Build it: a curvature passed only inward |
| cylinder r 5, its side removed, −1 | not done, `NotConnectedShell` | | Refuse, with the status |
| 20 cube with its bottom edges filleted r 3, top removed, −2 | valid, 3,261.19, 19/40/24 | the fillets take (1 − π/4)r²L an edge less r³(5/3 − π/2) at each mitred corner: 540 − 126π outside (r 3), 172/3 − 14π from the 16 × 16 × 18 cavity (r 1): 2,909⅓ + 112π = 3,261.191711 | Build it |
| the same, **−4** (past the fillets' radius) | not done, `UnknownError`, both joins | | Refuse, with the status. SolidWorks drops the fillets' faces ("Filleted faces are eliminated in the shell"); OCCT can't |
| the same, **−3, intersection join** (exactly the fillets' radius) | **never returns**, nor does FreeCAD 1.1.3's | | No rule refuses it before OCCT (the maintainer, 2026-12-03): the request's time limit ends it (`worker_timeout`, the worker replaced), and the session keeps the hang, as a pattern's copies step keeps one, until `check` with `fresh`, suggesting the arc join or another thickness |
| the same, −2, intersection join | not done, `UnknownError`; FreeCAD 1.1.3's "command not done" | | Refuse, with the status: the intersection join can't extend faces a fillet meets tangentially (M6.10's probe) |
| 20 cube (and a 40 × 30 × 20 box), every edge filleted r 3, a face removed that fillets border all round, −1 or −2, either join (M6.10's review) | valid, **the input unchanged**; FreeCAD 1.1.3's `makeThickness` the same (7,572.619359 and 23,340.849375, 26 faces) | | Refuse: no face offset |
| sphere r 5, no face removed, −6 | not done, status `NoError` | | Refuse: not done, whatever the status |
| §0's block, a blind hole's floor removed, −1.95, **intersection join** | valid, **63,108.628331**: the block unchanged, no face offset | 19,231.089856: the arc's 19,219.479597, but the kept hole's end sharp, π(r + t)²t, where the arc rounds it, 2π(r t²(1 − π/4) + t³/6) = 11.610259 more | Refuse: no face offset (§0) |
| §0's block, the top alone removed, −1.95, each join | valid: arc 15,479.356648, intersection 15,502.577166 | as §0's arc row, and with both holes' ends sharp, 2 × 11.610259 more (13,811.772 + 538.2π) | Build it: the one probed inward case the join changes |

Every offset face the probe built, but the cylinder's at −6, lies exactly the thickness from its face (measured from its middle to the face's surface), its normal opposite the face's as the result holds them. That is the rule §7 checks.

## 3. Topological naming

### What FreeCAD does

`makeElementShape(mkThick, shape, "THK")` names every element of the result from the maker's history, as any of its operations: an element `Modified` or `Generated` from one of the input's carries that element's name with `THK` and the relation; an element the input already had keeps its name; the rest are named from their upper elements. TestThickness's one test, a 10 mm cube with `Face1` removed and 1 mm inward, counts 51 names: the result's 11 faces, 24 edges, and 16 vertices, every one named (§5).

### What Silico names

The probe's history of the 20 cube with its top removed, 2 inward (OCCT's box numbers its top face `Face6`, and its top edges `Edge2`, `Edge6`, `Edge10`, and `Edge12`):

| The input's | What the maker says | What it is |
|---|---|---|
| each side and the bottom (`Face1` to `Face5`) | kept, and `Generated` one face | the face itself, now the outside of the wall; and its offset, the inside, 2 from it: 16 × 18 = 288 for a side, 16 × 16 = 256 for the floor |
| the top (`Face6`) | `Modified` into one face | the rim: the top less the cavity's mouth, a 20 square less a 16 one (144) |
| each top edge | kept, and `Generated` one edge | the edge, and the rim's inner edge |
| each other edge | kept | |
| each top vertex | kept, and `Generated` one vertex | the vertex, and the rim's inner corner |
| each other vertex | kept | |

Outward (2, the intersection join) every face but the top is kept and `Generated` its offset, now the outside; every edge and vertex `Generated` its offset's; and the top is `Modified` into the rim (176, a 24 square less a 20). The cylinder r 5 with its top removed, 4 inward, has the same shape of history: the side and the bottom kept and each `Generated` its offset, the top `Modified` into its ring. A face whose offset the arc join rounds off generates tubes from its edges and balls from its vertices (23 faces of the outward cube with the arc join: the five faces, their five offsets, eight quarter tubes from the eight edges that aren't the top's, four eighth balls from the bottom corners, and the rim).

So the history names every element of the result but the inner edges and vertices no input element made (the inside's vertical and bottom edges, its bottom corners), which are named by their faces, as N7 names any such edge. **Silico names** by the history, as it names a fillet's (docs/design/m2.7-naming.md):

- **A kept face, edge, or vertex keeps its name,** as a fillet's input does: the shell bites its base (`OpCode::Shell`, its input `Outside` at every stage, as `Fillet`).
- **An offset face is generated from its face:** `h0000001.shell.Face(G p0000001.pad.Face(G s0000001.sketch.Edge.6t7v8w9x))`, the inside of the pad's side `6t7v8w9x`. It is named by its face whatever the thickness, the join, or the side, so a reference to it survives a change of thickness (M6.10's test).
- **The rim is the removed face, modified one from one,** so it keeps that face's name (N7): `p0000001.pad.Face(G s0000001.sketch.Face1)`, the pad's top, is still the name of what's left of it. It is that face, cut back (SolidWorks' rim is the face it was). A removed face whose rim falls in pieces names them as any split, `M1/2` and `M2/2` by rank.
- **A tube or ball the arc join makes** is generated from its edge or vertex, as a fillet's face is from its edge.
- **An edge or vertex of the inside that no input element made** is named by its faces (N7's `U` form), so a fillet on the inside's vertical edge is named by the two offset faces it joins, and survives a change of thickness too.
- **FreeCAD's form** writes the op code `THK`, as `makeElementThickSolid` does.
- **The base's names follow its faces, whichever side of the wall they end up:** inward, a kept face is the wall's outside and its offset the inside; outward, the kept face is the inside (the cavity's) and its offset the outside. So `direction` set the other way moves a reference to a base's face (a sketch on it, a fillet of its edge) to the other side of the wall, by the history, as FreeCAD's element map does; the dialog (M6.11) should say so when the side flips with references downstream.

Adding the type word `shell` is a change of the naming scheme, as N10's three words were (decision 6).

## 4. FreeCAD's history

`git log --follow 1.1.3 -- src/Mod/PartDesign/App/FeatureThickness.cpp` has 21 commits; with `makeElementThickSolid`, `Part::Thickness`, and the task panel, these change behavior:

| Commit | What | In Silico |
|---|---|---|
| `a1bf6277f1` (2012) | Part's Thickness takes a compound of exactly one solid | The kernel takes a solid's shape; a base of more than one solid is refused (§7) |
| `c3f35d9f05` (2015) | PartDesign's Thickness: faces removed, `Value`, `Mode`, `Join`, `Reversed`; the tangent join refused by mapping it to intersection | The feature (M6.10), with `join` arc or intersection alone, and Skin alone (decision 3) |
| `83ce80f133` (2016) | Several faces at once | `faces` is a list |
| `d3b69112de` (2016) | Reverts a regression of `c3f35d9f05` in Part's Thickness: `Intersection` and `SelfIntersection` restored | Neither is a field: `Intersection` stays false, FreeCAD's default, and `SelfInter` isn't implemented by OCCT (decision 3) |
| `c3a8348861` (2018, #3571) | `makeOffsetShape` on a compound of one solid gives a shell: the solid is taken out first | The kernel hands OCCT the solid itself (M6.9) |
| `7da9b674fc` (2019, #3832) | The task panel reset the join to Arc on every edit | The dialog's test: Edit Feature opens on the stored `join` (M6.11) |
| `b01ebbc01e` (2019) | The intersection toggle | Not a field (decision 3) |
| `2f5e6ef85c` (2022) | Inward by default (`Reversed` true) | Inward is `direction`'s first value and the dialog's default (decision 2) |
| `47cc265b4f`, `de6038ff9b` (2023) | A Thickness may start with no face; then it is its base, placed as its base | Refused at the gate: a shell removes at least one face (decision 4) |
| `0af1ec2cf3` (2024, #15140) | No hard-coded maximum thickness in the task panel | The gate's maximum is a length's, a kilometre, and the kernel's offset refusals say the rest |
| `aab0b31aec`, `08dc14c97b` (2024) | Element maps: names from the maker's history; each solid thickened on its own and fused | Names from history (§3); one solid only |
| `70184ba59d`, `a56756d814` (2024, 2025) | Refine decoupled | Silico doesn't refine (as its other features) |
| `d8d85f05ff` (main, 2026-09, issue 5829) | Thicken in the base's local coordinates | A feature has no placement, but a polar pattern's copies are turned by their faces' locations: the kernel takes a turning location into the geometry before the offset (§1, §2) |
| `f4a9a68df2`, `903ab41a37` (main, 2026-08 and 09) | Recto-verso built from two skins, half the thickness each side; Pipe hidden | Not in 1.1.3. Fusion's *Both* waits for it (decision 2) |

None of them adds a check of the result: FreeCAD 1.1.3 takes OCCT's thick solid as it comes, valid or not, turned outward.

## 5. FreeCAD's tests

| Test (1.1.3) | What | Port |
|---|---|---|
| `TestThickness.testReversedThickness` (PartDesign) | A 10 mm `AdditiveBox`, `Face1` removed, 1 inward, Skin, Arc: 11 faces, 51 element names | M6.10's oracle case, its box sketched and padded (primitives leave the app); M6.9 checks the counts on the kernel: 11, 24, 16, so 51. By hand, its volume is 1,000 − 9 · 8 · 8 = 424 |
| `PartFeaturesTest.testThickness` (Part, C++) | A 1 × 2 × 3 box, `Face1` removed, 0.25 outward, Intersection: volume 4.9375, area 42.5, box (0, −0.25, −0.25) to (1.25, 2.25, 3.25), 51 names | M6.9, on the kernel. By hand: 1.25 · 2.5 · 3.5 − 6 = 4.9375; area 8.75 + 8.75 + 6.25 (outside) + 6 + 6 + 4 (inside) + 2.75 (the cap) = 42.5 |
| `TopoShapeExpansionTest.makeElementThickSolid` (Part, C++) | A unit cube, its first two faces (x = 0 and x = 1) removed, 0.1 outward, Arc: area 9.4911509 ± 1e-6, 16 wires, 74 names | M6.9, on the kernel. By hand: the four faces inside (4), the four offset (4), four quarter-tubes r 0.1 (0.2π), and two caps, each a 1.2 square with corners of r 0.1 less the unit square (0.4 + 0.01π): 8.8 + 0.22π = 9.491150 |
| `TopoShapeTest.testTopoShapeMakeThickness` (Part, Python) | `Box1`, 1 × 2 × 2, its first two faces (x = 0 and x = 1) removed, 0.1 outward, Arc, at tolerance 1e-4: 74 names, nothing measured | M6.9, on the kernel, with its area by hand: the four faces inside and their offsets (8 each), four quarter tubes r 0.1, 1 long (0.2π), and two caps, each a 2.2 square with corners of r 0.1 less the 2 square (0.8 + 0.01π): 17.6 + 0.22π |
| `TestPartApp.testIssue2876` | A cylinder in Pipe mode, its wall read by a spreadsheet | Not ported: Pipe mode and spreadsheets |
| Main's `testCase5829ThicknessOnRotatedFillet`, and its recto-verso tests | A rotated, filleted wedge; recto-verso | Not 1.1.3's; silico-kernel's `a_solid_a_polar_pattern_turned_is_shelled_as_the_same_solid_placed_where_it_lies` stands in for the first (a corner-filleted cube turned by a polar pattern, FreeCAD's volumes, areas, and counts for the copy baked), as a translated shape can't reach issue 5829 |

## 6. SolidWorks and Fusion

docs/ux/solidworks.md (§5, *Shell*) and docs/ux/fusion.md (*Shell*) have them, each line with its source. What they settle here:

- **Behavior (SolidWorks):** faces removed, one thickness, inward unless *Shell outward*; no face removed makes a closed hollow part; fillets go before the shell; a failure says a face may offset into another, a small face may need removing, or a face's radius of curvature may be under the thickness, and its diagnostics point at faces.
- **The dialog (Fusion):** *Type* (Sharp or Rounded Offset), faces picked in the canvas or a body in the browser, *Direction* (Inside, Outside, Both), and the thicknesses.

## 7. What Silico does

### The kernel (M6.9)

`Op::ThickSolid { shape, faces, thickness, join }`, as dumb as `Copies`: a solid's shape, the faces to remove numbered from 1 in `TopExp::MapShapes` order (as a fillet's edges), a signed thickness (negative toward the material, as OCCT takes it), and the join, `Arc` or `Intersection`. It hands OCCT the faces in increasing order, as a fillet's edges (OCCT keeps them in the order given, and its quilt's order can change a result, §0), and runs `MakeThickSolidByJoin` single-threaded, at FreeCAD's tolerance (1e-7), in Skin mode, with `Intersection`, `SelfInter`, and `RemoveIntEdges` off, and replies `Built`, its history the solid's: every face, edge, and vertex kept, modified, and generated, as §3's table has them. Its refusals are data:

- **Before OCCT,** by `check_thick_solid`, which the core runs before sending as the worker does on receiving: a thickness that isn't finite, is within 1e-7 mm of none (OCCT's `NullOffset`), or is past a kilometre; no face; a face listed twice; and, against the shape, a face it hasn't (`ElementMissing`, `faces`), every face of the solid (`EveryFaceRemoved`: nothing left to offset, and OCCT returns the solid unchanged), and a shape that isn't one solid and nothing else (`NotOneSolid`, with its faces, edges, and vertices in no solid; FreeCAD's `a1bf6277f1`, and `c3a8348861`'s compound: a loose face removed beside a solid made it a closed hollow). The kernel and the fake refuse these by one rule, `silico_protocol::thick_solid_refusal`, which both reach through `thick_solid_faces` (the faces in increasing order, or the refusal). OCCT is given a copy of the shape's topology, since its offset changes the topology it's given.
- **OCCT's own:** a throw, in its words (`Occt`); a maker that isn't done, with `BRepOffset_MakeOffset::Error()` as data (`OffsetNotDone`, its status one of OCCT's eleven by name, or, for one a later OCCT adds, OCCT's own number, "unknown to Silico"), which names no face, since OCCT keeps none.
- **Silico's checks of the result,** after OCCT says it's done, each deciding in Rust from facts the bridge reads:
  - **no face offset** (`NothingOffset`): no kept face generated an offset face, so the result is the input: a wall past the solid's middle (the cube at −11, §2), or a blind hole's floor removed with the intersection join (§0), so its words name neither cause alone;
  - **an offset off its face** (`OffsetsOff`, naming every such face and how far its offset lies): an offset face that doesn't lie the thickness from its face, beyond OCCT's tolerance (1e-7 mm), at any point sampled: its own surface at the middle of its UV bounds and at each edge's ends and middle on it (exact points of the offset, where a vertex's or an edge's 3D point is only within its tolerance). OCCT has offset a curved face through its centre of curvature: wholly (the cylinder at −6, §2), or only near the end where its edges reach (a frustum r 5 to 1, 10 tall, its base removed and 2 inward, its side's offset carried past its apex: 264.169781 where 264.285985 is right, M6.9's break-it, which one sampled middle missed; FreeCAD 1.1.3's makeThickness builds the same 264.169781 with either join, valid (talos, 2026-12-18): OCCT's wrong result, which Silico refuses, its side's offset 1.342516 from the side). This is SolidWorks' "radius of curvature which is smaller than the shell thickness", as an exact check of what OCCT built, not an estimate of the curvature beforehand. Each point is measured against the face's surface as OCCT extends it where the intersection join, or a removed face's cap, carries an offset face past it (`BRepOffset_Tool`'s `EnlargeGeometry`), the bridge's `measured_surface`: a plane, cylinder, cone, sphere, or torus, trimmed or not, against the whole surface (a rectangular trim's basis, which OCCT extends and projects onto exactly; a sweep's walls along an arc are cylinders and cones trimmed to it), but a cone against its face's own nappe, whose end is its apex (its other nappe isn't the face's, and near the apex lies nearer than the face to an offset outward from it; #709 showed measuring against both refuses true offsets), and where OCCT's projection finds no foot on the nappe, the distance in closed form (#731, Fable's ruling of 2026-12-18): with ρ the point's distance from the axis, h its distance along the axis from the apex into the nappe, α the half-angle, and s = ρ sin α + h cos α, for s > 0 the foot lies on the nappe, |ρ cos α − h sin α| away, and must be the thickness; otherwise it's the apex, the nappe's end, √(ρ² + h²) away, off only if nearer than the thickness. A pointed cone's offset apex lies on its axis, where OCCT's projection has a whole circle of feet and gives none: a cone r 5, 10 tall, its base removed, 1 inward (either join) or 1 outward (the intersection join), was refused as unmeasured, and is built, as FreeCAD 1.1.3 builds it, its volume by hand (139.277466 inward, 250π/3 − π(10 − √5)³/12; 217.817283 outward, π(10 + √5)³/12 − 250π/3; the outward arc join's ball on the apex, 217.101752, was built before); and any other surface (a B-spline patch: a loft's wall, a fillet's blend) as the face holds it, its bounds ends where it isn't closed, so a point past such an end has its nearest point on it. The bridge reports facts, and Rust decides (`offsets_off`): of the points whose nearest point isn't on an end, the distance furthest from the thickness (not a number if any has no nearest point); and of those whose nearest point is on an end, the least distance, and how many. A point past an end is the thickness from OCCT's extension of the surface, so at least that from the surface itself: it's off only if it's nearer than the thickness by more than the tolerance, since no true offset, of the surface or of an extension of it, comes nearer; a point not past an end is off if it's further or nearer, or has no nearest point (the M6 review's P15-H: a tapering loft's walls shelled inside, or outside with the intersection join, read 1.09 to 1.99 mm off at 1 thick and were refused, the ruled loft's flat walls too, and a square swept round an arc, outside with the intersection join, read as unmeasurable; a slanted side swept round an arc, or revolved, its face a cone, outside 0.5, read 0.20162 from its other nappe; FreeCAD 1.1.3 builds each, and so does Silico, its volume FreeCAD's; a smooth loft of circles r 5, 10, 5 shelled 5.5 inside, past its end radius, is still refused, its offset 2.22 from the wall near the top, where FreeCAD's result with the arc join is invalid, and with the intersection join OCCT gives the loft back unchanged, `NothingOffset`). A shape whose every offset point is past its surface's end isn't refused by this check unless one is nearer than the thickness (the worker logs, at debug, each offset face with points past its surface's end);
  - **an offset face narrower than OCCT's tolerance** (`ResultInvalid`; its area at most the tolerance times its box's diagonal): a wall as thick as the solid, or within the tolerance of it, its offset landing on a removed face's plane (a 20 × 20 × 4 plate, its top removed, 4 inward with the intersection join, which OCCT calls valid with four offset faces of no area, hollowing nothing);
  - **an inward wall holding no less than its base** (`ResultInvalid`; #731, Fable's ruling of 2026-12-18): an inward wall takes material away, so its result holds less than its base. A result whose quick volume (`rough_amounts`, the measure `amount_of` runs) is below its base's by more than 1e-5 of the base's diagonal cubed passes; any other is measured precisely, the base and the result, and refused unless it's less (`grew_inward`). OCCT's wrong result it catches: a pointed cone r 5, 10 tall, its base removed, 5 inward with the arc join, past 2√5 = 4.472136, where its cavity vanishes and by hand nothing is hollowed; OCCT builds it valid, 3 faces, 6 edges, 4 vertices, at 262.143801, more than the cone's 250π/3 = 261.799388, and FreeCAD 1.1.3's makeThickness gives the same (talos, 2026-12-18); with the intersection join OCCT gives the cone back unchanged, `NothingOffset`. Just past 2√5 OCCT's arc join builds a protrusion that grows from nothing (FreeCAD 1.1.3's at 4.4722, 4.473, 4.475, 4.5: 1.500e-4, 2.020e-3, 6.672e-3, 6.203e-2 over the cone, all valid), and the precise measure sees it (Silico's at 4.472136, 4.47214, 4.47215: 1.054e-7, 9.472e-6, 3.289e-5 over, each refused, talos, 2026-12-18; the first within the precise measure's 1e-9 of the volume, 2.6e-7, so not promised; from 4.47215 on, pinned). Accepted, not refused: a protrusion smaller than the precise measure tells from none, which lies within about 1e-7 mm of 2√5, where the cavity is as small; and every outward wall, which isn't judged, since it can hold less than its base (a 1 × 2 × 3 box, a face removed, 0.25 outward: 4.9375 < 6). Every inward row of §2 that's built is still built, the cube at −9.9 (a cavity of 0.404 in 8,000, within 1e-5 of its diagonal cubed, 0.416) measured precisely. The quick measure is OCCT's default integration, which can be 1% off on a face trimmed by curves: a result that grew by less than its error past the slack can pass on it, unmeasured. Nor does it catch a wrong result that holds less than its base: an inward wall thicker than a floor or flange on the removed face, which OCCT carries past the open face or cuts through (#735; the next check takes the first where the removed face lies on the base's box). This checks OCCT's result by its volume, which FreeCAD doesn't (`FeatureThickness.cpp` and `makeElementThickSolid` only call `MakeThickSolidByJoin`): a departure from following FreeCAD on OCCT's wrong results, by Fable's ruling, one revert undoing it;
  - **an inward wall reaching outside its base** (`ReachesOutside`, the code `invalid_result`; #735, Fable's ruling of 2026-12-18): an inward wall takes material away and adds none, so its result lies inside its base. The tight boxes of the base and of the result (two `AddOptimal` boxes) are compared, and a result any side of whose box passes the base's by more than 1e-7 and the result's largest tolerance (the most of its vertices', edges', and faces', at least 1e-7, as the solid classifier takes it; Fable's ruling, no share of the base's size) is refused, by how far (`reaches_outside`), in the shell's words "the shell of {base}'s solid reaches {d} mm outside it: the wall is thicker than a floor or flange on a removed face", {d} to six significant digits (3, 0.123457, 2.3e-7, never 0), with "make the wall thinner than the thinnest floor or flange the removed face bounds". What it catches: a cup r 40, 30 tall, its floor 1 thick across r 20 and its wall 20 thick (the profile (0, 0), (40, 0), (40, 30), (20, 30), (20, 1), (0, 1) revolved about y), its bottom removed and shelled 4, 4.6, 5, or 6 inward, either join: OCCT carries the floor's offset t − 1 below the open bottom and calls the solid valid, 18,704π + 160π² + 128π/3 = 60,473.526983 at 4 with the arc join (FreeCAD 1.1.3's makeThickness the same, its box's least y −3, 10 faces, 14 edges, 9 vertices; 60,972.030221 with the intersection join), where by hand nothing of the floor is hollowed and the shell is 55,537.02 (17,680π = 55,543.36 with the intersection join, its wall's offset at r 24 down to the bottom; the arc join's, a circle r 4 about the floor's edge at r 20, y 1, takes 6.33 more below y = 1); and the same with a cone standing on the floor (r 5 at y = 1 to its point at y = 11), whose offset apex, unmeasured, refused it before #731's closed form. At 0.5 inward the cup is built inside its base, as FreeCAD builds it: 2,549.75π + 2.5π² + π/12 = 8,035.211679 with the arc join, 2,559.875π = 8,042.084494 with the intersection join (the floor's and the wall's offsets meeting at r 20.5, y 0.5). What it doesn't catch, OCCT's wrong result, which FreeCAD 1.1.3 builds the same and Silico accepts: a wall thicker than a flange that OCCT cuts through inside the base's box, a post r 4.75, 10 tall, on a flange r 15, 0.5 thick (the profile (0, 0), (15, 0), (15, 0.5), (4.75, 0.5), (4.75, 10), (0, 10)), its bottom removed and shelled 4 inward with the arc join: 634.798066 (FreeCAD's the same, its box's least y 0), where by hand the post's cavity is under π · 0.75² · 6 ≈ 11 and the shell about 1,016; a cone on such a flange the same (252.664771). An overshoot within the result's tolerance and 1e-7 is accepted, as beyond what OCCT can tell; the cup shelled 1.0005 inward, its floor's offset 5e-4 past the bottom, is refused, reaching 5e-4 outside (5.001e-4 with the arc join), its result's tolerance 2e-7 (1e-6 with the arc join), as the wrong cups' at 4 to 6 are. Nor does it catch a removed face that doesn't lie on the base's box (a floor recessed in a foot ring, or a part turned off the axes). No classification of points and no containment boolean (Fable's ruling). Like the inward volume check, this checks OCCT's result, which FreeCAD doesn't: a departure from following FreeCAD on OCCT's wrong results, by Fable's ruling, one revert undoing it;
  - **invalid or inside out** (`ResultInvalid`), as every operation's result is checked (`checked_result`), and as a boolean's: a volume well below none (§0's both floors and the top, on 0001 alone).
- **For OCCT's tracker** (OCCT's wrong results Silico refuses, valid by OCCT's check, as FreeCAD 1.1.3 keeps them; not filed): the frustum r 5 to 1, its base removed, 2 inward, 264.169781 where 264.285985 is right, its side's offset carried past its apex onto its other nappe; the pointed cone r 5, 10 tall, its base removed, inward past 2√5 with the arc join, a protrusion where nothing should be (262.143801 at 5, the cone 261.799388); and the cup r 40 with a 1 mm floor, its bottom removed, 4 inward, its floor's offset carried 3 below the open bottom (60,473.526983 with the arc join, where 55,537.02 is right; #735), and the same with a cone on its floor. The offset check finds the first because it measures each sampled point to the face's surface, not to the face: the bridge projects onto the basis surface with `GeomAPI_ProjectPointOnSurf` (`measured_surface`, `read_offset`), a cone's bounded at its apex, never onto the face's trimmed patch (verified from the bridge, 2026-12-18: the frustum's offset top edge reads 1.342516, its distance from the side's line by hand, its foot at z = 8.5 inside the face; where the two differ, a square swept round a quarter arc and shelled outside with the intersection join, its walls cylinders trimmed to the arc and their offsets carried past the trim, reads the thickness against the whole cylinder and is built, as FreeCAD builds it, where projected onto the trimmed patch it read as unmeasurable, `shell_documents.rs`). The second passes that check (its offset lies the thickness from the nappe where it's sampled) and is caught by the volume.
- **What it doesn't refuse:** a face of an input whose offset the trimming removed whole, since an inward offset may close a face away (a small face between two that meet); only a shell in which no face at all was offset is refused.

The fake kernel gets a symbolic thick solid: bytes that say what made it, a history of faces (each kept face kept and generating one offset face, each removed face modified into one, every edge and vertex kept), its measures its input's, and its refusals before OCCT, so the core's tests of a shell's steps, keys, and refusals run without OCCT. The names of every element, the rim's inner edges and corners and the outward arc's tubes and balls included, are tested in M6.10 on the real kernel's histories recorded as fixtures (`crates/silico-core/tests/fixtures/histories/`, as the fillet's and the boolean's are), so they too are reached without OCCT.

### The `shell` type (M6.10): **approved, and built**

It changes the format (`document-schema.json`, a protected file), so it was the maintainer's to approve, as every type has been: he approved it on 2026-12-03, after Fable's review, with decisions 2 to 6 below taken as recommended, the hang at a fillet's radius left to the worker's time limit (*Open questions*), and naming scheme 7 (decision 6). M6.10 built it as written here.

```json
{
  "id": "h0000001", "type": "shell", "v": 1, "name": "Shell", "base": "p0000001",
  "faces": ["p0000001.pad.Face(G s0000001.sketch.Face1)"],
  "thickness": 2,
  "direction": "inside",
  "join": "arc"
}
```

- **`base`:** the feature whose solid is shelled, consumed as a fillet's base is (the gate's consumed solids, M2.2).
- **`faces`:** the faces removed, each its stable name in `base`'s solid, at least one, none twice, kept in the order written as a fillet's `edges` are, and found when the step runs as they are (M2.8: `references::look_up`), so a face renamed upstream is found again or fails loudly with candidates, never re-pointed. The kernel hands OCCT the faces in increasing order, so their order in the file changes no result.
- **`thickness`:** a length above 0, at most a kilometre: the wall's.
- **`direction`:** `inside` (the default the dialog opens on, as FreeCAD's since `2f5e6ef85c` and SolidWorks') or `outside` (SolidWorks' *Shell outward*). Fusion's third, `both`, is left for later (decision 2).
- **`join`:** `arc` or `intersection`, FreeCAD's two; the dialog labels them as Fusion's *Type*, Rounded Offset and Sharp Offset. A join only matters where offset faces part (convex edges outside, concave ones inside).
- **No `mode`, no `intersection`:** Skin alone, `Intersection` false, as FreeCAD's defaults (decision 3).

**The gate's refusals** (`invalid_input`, from the text alone, every one at once):

| Refusal | Parameter |
|---|---|
| No face | `faces` |
| A face named twice | `faces.N` |
| A name that isn't a face's (an edge's, a vertex's), or that doesn't read, or an unstable one | `faces.N` |
| A thickness of 0 or less, or past a kilometre | `thickness` |
| A `direction` or `join` that isn't one of its words | `direction`, `join` |
| A `base` that isn't a feature with a solid before this one, or one another feature consumes | `base` |

```json
{"code": "invalid_input", "message": "shell h0000001 removes no face: a shell opens its solid where it removes faces", "feature": "h0000001", "elements": [], "elements_total": 0, "parameter": "faces", "cause": null, "suggestion": "name at least one face of p0000001's solid to remove, as query or elements gives it", "candidates": [], "ranking": [], "advice": null}
```

```json
{"code": "invalid_input", "message": "shell thickness must be a length above 0 mm and at most 1000000 mm (a kilometre), got 0", "feature": "h0000001", "elements": [], "elements_total": 0, "parameter": "thickness", "cause": null, "suggestion": "give the shell a valid thickness; to thicken outward, set direction to outside", "candidates": [], "ranking": [], "advice": null}
```

**The rebuild's refusals:**

| Refusal | Code | Parameter | Elements |
|---|---|---|---|
| A face not found in `base`'s solid | `reference_broken`, with candidates | `faces.N` | the name |
| Every face of the solid removed | `invalid_input` | `faces` | none |
| A base of more than one solid | `invalid_input` | `base` | none |
| OCCT threw, or isn't done | `kernel_failed`, OCCT's words as the cause, or its status in the message | none | none (OCCT names none) |
| No face offset | `kernel_failed` | none | none |
| An offset off its face | `kernel_failed` | `thickness` | each face, by its name in the base's solid |
| The result invalid, or inside out | `invalid_result` | none | none |
| An inward wall reaching outside its base (#735) | `invalid_result` | `thickness` | none |
| The thick solid hung (`worker_timeout`) | `worker_timeout`, kept for the session as a pattern's copies step's hang is (`Hang` in recompute.rs, one rule for both), never on disk, `check` with `fresh` asking again | none | none |

The shell's step words the kernel's refusal (`shell::Shell::refused`), which carries it as data, naming each face at fault by its name in the base feature's element map, the map it found the removed faces in.

```json
{"code": "reference_broken", "message": "faces.0, \"p0000001.pad.Face(G s0000001.sketch.Face\"…, names no element of p0000001's solid: it isn't one of the elements that solid is made from, or an edit before this feature removed or remade it", "feature": "h0000001", "elements": ["p0000001.pad.Face(G s0000001.sketch.Face1)"], "elements_total": 1, "parameter": "faces.0", "cause": null, "suggestion": "name the face as its feature now names it: the candidates are the likeliest, none taken for it", "candidates": ["p0000001.pad.Face(G s0000001.sketch.Edge.6t7v8w9x)"], "ranking": [{"shared": [], "unshared": ["s0000001.sketch.Face1"], "same_feature": true, "nearest": null}], "advice": null}
```

```json
{"code": "kernel_failed", "message": "the shell can't make a wall 6 mm thick inside p0000002.pad.Face(G s0000002.sketch.Edge.c0000001) (its offset lies 4 mm from it): the thickness passes the face's curvature", "feature": "h0000001", "elements": ["p0000002.pad.Face(G s0000002.sketch.Edge.c0000001)"], "elements_total": 1, "parameter": "thickness", "cause": null, "suggestion": "make the wall thinner than the face's smallest radius of curvature on the side it's thickened to, or set direction to outside", "candidates": [], "ranking": [], "advice": null}
```

```json
{"code": "kernel_failed", "message": "the kernel couldn't shell p0000001's solid: OCCT's offset stopped (UnknownError)", "feature": "h0000001", "elements": [], "elements_total": 0, "parameter": null, "cause": null, "suggestion": "try another thickness, or remove fewer faces: a wall as thick as, or thicker than, a fillet's radius, or than a face is wide, can't be offset, nor can one a few nanometres thin", "candidates": [], "ranking": [], "advice": null}
```

```json
{"code": "kernel_failed", "message": "the shell offsets no face of p0000001's solid: OCCT gave it back unchanged", "feature": "h0000001", "elements": [], "elements_total": 0, "parameter": null, "cause": null, "suggestion": "make the wall thinner than half the solid's least width; if a removed face is a blind hole's floor, try the arc join", "candidates": [], "ranking": [], "advice": null}
```

```json
{"code": "invalid_result", "message": "the kernel's shell of p0000001's solid isn't a valid solid", "feature": "h0000001", "elements": [], "elements_total": 0, "parameter": null, "cause": "BRepCheck_Analyzer: the result is invalid", "suggestion": "try another thickness or join: a wall as thick as half the solid's width, or thinner than the kernel's precision, isn't a solid", "candidates": [], "ranking": [], "advice": null}
```

```json
{"code": "worker_timeout", "message": "the kernel worker timed out", "feature": "h0000001", "elements": [], "elements_total": 0, "parameter": null, "cause": null, "suggestion": "check with fresh (silico check --fresh) to ask the kernel again; if the shell hangs again, try the arc join, or a thickness other than a fillet's radius", "candidates": [], "ranking": [], "advice": {"try_again": {"once_more": false, "why": "shelling this solid hung, which a busy machine can cause as well as the shapes; the session keeps that rather than wait on it at every rebuild"}}}
```

Each message is the words M6.10 writes (`silico-core`'s `shell.rs`, and its tests); the parameters, codes, and elements are the design.

**Names:** §3. The step's key holds its base's naming key and each face as written, as a fillet's (`Step::Dress`).

**Timeline edits and suppression:** a shell is a child of its base, as a fillet is.

### The tests (M6.9 to M6.11)

- **M6.9, on the kernel:** every row of §2 by name, each built with its volume, area, counts, and validity by hand (the cube's 3,392 and 3,552, 11, 24, 16; 4,672 and 4,864; the outward arc's 4,000 + 496π/3 and 4,160 + 172π; the cube open top and bottom, 2,880; the cylinder's 244π and 162π; −9.9's 7,999.596; +6's 1,254π + 90π²; the filleted cube's 2,909⅓ + 112π; §0's block with the top alone removed, by each join; a located cube), or refused as data and none a crash (the cylinder r 5 at −6 `OffsetsOff` naming the side; at −5 and the cube at +1e-6, OCCT's throws; the cube at −11 and the blind floor with the intersection join `NothingOffset`; both floors and the top with the intersection join, `UnknownError`; −10's and −1e-6's invalid results; −20's `UnknownError`; the side removed, `NotConnectedShell`; the sphere's not done with `NoError`; every face, no face, a repeat, a missing face, two solids); FreeCAD's Part tests (§5) by hand; every history entry of the cube, inward and outward with each join, by hand (§3's table, each offset face 2 from its face and of its area, and for the outward arc each tube from its edge and each ball from its vertex, by count and place); the faces in either order giving the same bytes and history; and determinism: two workers and the pool give the same bytes.
- **M6.8, the regression:** the blind hole's floor valid 100 times in 100 on both platforms, its volume by hand (§0).
- **M6.10, through the document:** the cube's 3,392, and outward 4,672 (intersection) and 4,000 + 496π/3 (arc), so `direction` and `join` each change the result; every gate refusal of the table above, each with its code, parameter, and elements, all at once in one edit, and the thickness's bounds (1e-6 and 1,000,000 taken, 0 and 1,000,000.000001 refused); every rebuild refusal with its code, parameter, and elements; a pad 20 × 20 × L's top face, removed by name, found again after L changes, its volume 400L − 256(L − 2) by hand, and `reference_broken` with candidates once the face is gone; a fillet on an inside vertical edge surviving a change of thickness, its axis at the new inside corner; the faces written in two orders giving the same names; every name of §3 on the real kernel's recorded histories (the cube inward, and outward with the arc: each tube from its edge, each ball from its vertex, the rim's inner edges and corners); the oracle's cases (TestThickness's, and the Part tests as sketched pads), with `Refine = False`. The harness learns the shell; its cases sit on origin planes. M6.8's blind hole can't be an oracle case: FreeCAD's OCCT, without 0001, fails it about one run in ten.
- **M6.11, the dialog:** OK writes what the typed `add_feature` would; an unstable face is refused saying why; Edit Feature opens on the stored `join` (`7da9b674fc`'s bug); Cancel restores the text byte for byte.

### Protected files the steps touch

- **M6.8:** none, as neither fix moves a stress entry (§0); had one, `tests/determinism/stress-reference.json`, each entry listed, the maintainer's OK first.
- **M6.10** (the maintainer approved exactly these for its pull request, 2026-12-03):
  - `crates/silico-core/tests/contract/document-schema.json`: the `shell` type, its enums `ShellDirection` and `ShellJoin`, and `NamingScheme`'s `[5, 6, 7]` and description;
  - `commands/add_feature.json` and `commands/remove_feature.json`, which hold the document's types;
  - `crates/silico-mcp/tests/contract/tools.json`, as `add_feature`'s and `remove_feature`'s schemas grow;
  - a new `crates/silico-core/tests/contract/naming-scheme-7.silico` (a shell inward, one outward with the arc join, a fillet on an inside edge, and a mirror about the rim by the rim's name); `naming-scheme-5.silico` and `naming-scheme-6.silico` stay as they are;
  - `commands/examples/version/result.json` and `commands/examples/replace_text/refused-no-naming.json`, their scheme 6 to 7;
  - the six `tests/golden/*.silico` documents' `naming` line, 6 to 7, as #527 did 5 to 6;
  - a new `tests/oracle/shells.silico` (TestThickness's case and the Part tests as sketched pads, and the cube's 3,392), and `tests/determinism/oracle-reference.json`'s entries for them, by addition.

## Decisions

Each had a recommendation, for the maintainer, or for Fable under his standing brief. Decision 1 was taken for M6.8; the maintainer took decisions 2 to 6 as recommended on 2026-12-03, after Fable's review, and M6.10 built them.

1. **Which fix for the blind hole's floor** (§0; open decision 8 is to fold the fix into 0001).
   - Options:
     - (a) Fix A, the comment's `MakeShells` reordering, folded into 0001, its header naming the comment, as the plan wrote it.
     - (b) Fix B, #1718's change, backported, as a patch of its own (0006), its header naming #1718 and #1717, dropped when #1718 lands.
   - **Recommended: (b),** and **taken** (the coordinator, 2026-12-03, for #636). It is the fix upstream took and asked to land first, so Silico's patch matches what a later OCCT holds, and drops cleanly; it changes only a cap whose pieces run with the offset faces, where (a) reorders every thick solid's caps; and the policy asks each patch to exist upstream as a pull request or issue, which a comment isn't. 0001 stays #1600's change alone, as #1600 now is. Both pass every probe, and neither moves a stress entry (§0). (a) was probed too, with its results kept in §0 and #636.
2. **The side, and its field.**
   - Options:
     - (a) `direction`: `inside` or `outside`, Fusion's words, with room for `both` (recto-verso, FreeCAD main's `f4a9a68df2`) once it's built.
     - (b) `reversed`, as the plan wrote it, true for outward.
     - (c) `outward`, a boolean, SolidWorks' *Shell outward*.
   - **Recommended: (a),** and **taken** (the maintainer, 2026-12-03): `direction`, `inside` or `outside`, its own `$defs` enum, `ShellDirection` (`Direction` is the tangent constraint's). It reads the same in the file as in the dialog, and a third side is a new word, not a new field. (b)'s `reversed` means *inward* in FreeCAD (`Reversed`, "Apply the thickness towards the solids interior"), so the same word would mean the opposite in the two; and a pad's `reversed` flips a sweep, not a side.
3. **What of OCCT's and FreeCAD's options to carry.**
   - Options:
     - (a) `join` alone: Skin mode, `Intersection` false, one thickness.
     - (b) FreeCAD's set: `mode` (Skin, Pipe, RectoVerso) and `intersection` besides.
   - **Recommended: (a),** and **taken** (the maintainer, 2026-12-03): `join`, `arc` or `intersection`, the kernel request's own words (`ThickJoin::word`), its `$defs` enum `ShellJoin`; Skin mode, no `intersection`, one thickness. Pipe takes a shell's faces, not a solid's (FreeCAD's main hides it, `903ab41a37`); RectoVerso isn't built by OCCT and is main's, not 1.1.3's; `Intersection` is off by default in FreeCAD and in neither SolidWorks nor Fusion. SolidWorks' multi-thickness is a later field, added without renaming anything.
4. **No face removed.**
   - Options:
     - (a) Refuse it: a shell removes at least one face.
     - (b) FreeCAD's: no face is a copy of the base.
     - (c) SolidWorks' and Fusion's closed hollow, built otherwise than `MakeThickSolid` (which gives the solid offset inward, §2): the offset solid cut from the base.
   - **Recommended: (a) now,** and **taken** (the maintainer, 2026-12-03): `faces` names at least one face, each by its stable name as a fillet's edges are (M2.8), and none is refused at the gate. (c) later as its own step with its own oracle. (b) makes a feature that does nothing, which every other Silico feature refuses (S7, #386). A hollow solid with no opening is rare in printed parts (its powder or support can't escape), and it needs a cavity's naming of its own.
5. **Where an offset that passes a face's curvature is caught.**
   - Options:
     - (a) The kernel checks each offset face's distance from its face after OCCT builds it (§7).
     - (b) The core estimates each face's least radius of curvature before sending.
     - (c) Neither: build what OCCT builds, as FreeCAD does.
   - **Recommended: (a),** and **taken** (the maintainer, 2026-12-03): the kernel's offset check stays, the B-spline question closed by a real case first (*Open questions*). It is exact about what OCCT built, needs no estimate of curvature for B-splines, and names the face. (c) passes the cylinder at −6, a valid solid of the wrong shape.
6. **The naming scheme.** `shell` is a new type word, which a scheme-6 reader refuses.
   - Options:
     - (a) Scheme 7, a superset of 6 as 6 is of 5, adding the word; 5 and 6 read as they are.
     - (b) Scheme 6 takes the word, since no document of 6 has left Silico's hands.
   - **Recommended: (a),** and **taken** (the maintainer, 2026-12-03): scheme 7, a strict superset of 6, which reads 5, 6, and 7, every save writing 7 (docs/design/m2.7-naming.md, N11). The hole feature takes 8 after it. As N10 added its three words with 6: a scheme names the words it reads, and a scheme-6 Silico given a shell's name refuses it by number, not as a name it can't read.

## Open questions, after M6.9, closed by M6.10

M6.9 settled the two it was left: every offset face is now checked along its edges as well as at its middle (the frustum past its apex showed the middle alone misses a face offset through its centre of curvature only near one end), and at OCCT's tolerance, 1e-7, not 1e-6 (a cylinder shelled 4e-7 past its axis was built with a pinhole under 1e-6). M6.10 closed the last two:

- **A B-spline face** (none of Silico's sketches makes one; a fillet between curved faces can, and so can M6's lofts, every wall of which is one): the offset's points are projected onto its surface as built, which ends at its own domain, so an offset the intersection join extends past it could have been measured as off. **Closed by M6.10 on the premise that only fillets make one, and reopened by the M6 review (P15-H): a loft's walls did.** A tapering loft (squares 20, 16, 10 at 0, 10, 20), its top removed, 1 thick, was refused inside with either join and outside with the intersection join, ruled or smooth, each wall's offset carried past its patch's end to the top's plane (or to its neighbour's outside), and read 1.09 to 1.99 from the patch's end; and a square swept round an arc, outside with the intersection join, its walls cylinders trimmed to the arc, read as unmeasurable, OCCT's projection onto an analytic surface keeping no foot outside its bounds. FreeCAD 1.1.3 builds all of them, valid. Now settled as §7 has it: a plane, cylinder, sphere, or torus, trimmed or not, is measured against the whole surface, and a cone against its face's own nappe, whose end is its apex, a point without a foot on it worked in closed form (§7; a slanted side swept round an arc or revolved, a cone, was refused, its offset read against its other nappe); and a point whose nearest point lies on a surface's end is off only if it's nearer than the thickness (it's the thickness from OCCT's extension, so at least that from the surface); each of those shells is built, its volume FreeCAD's (`shell_documents.rs`), and every refusal below stands. The refusal's words, "the thickness passes the face's curvature", stay: only a point nearer than the thickness, one further whose nearest point isn't on its surface's end, or one with no nearest point, is refused now, and a flat wall's true offset has none of them. The M6.10 case, which still holds, on the real kernel through the document (silico-kernel's `shell_documents.rs`): a cylinder r 10, 20 tall, a hole r 4 through its side, the hole's rim (a convex edge between two cylinders) rounded r 1 (a B-spline surface), its top removed, shelled with the intersection join inward and outward, 0.5 and 1 thick: every one built, its volume FreeCAD 1.1.3's (`Part.makeThickness`, join 2, tolerance 1e-7, each valid) to 1e-5, as the fillet's own volume is (872.590470, 1,701.508775, 919.388971, 1,888.735487; the fillet's 5,779.476436). Where the intersection join meets a fillet tangent to its neighbours (a boss's rounded root, a B-spline; or the filleted cube's r 3), OCCT's offset stops (`UnknownError`), and FreeCAD's `makeThickness` of the same says "BRep_API: command not done": OCCT's limit, refused as data, before the check is reached. The probe found one refusal FreeCAD doesn't make, with the arc join: the boss's concave r 1 fillet shelled outward exactly 1, its radius, where the fillet's offset degenerates to its spine; OCCT builds a sliver face 0.999999 from the fillet (FreeCAD's result valid, 1,829.163875), and Silico refuses it as off its face, naming the fillet's faces, with the advice to make the wall thinner than its radius. That is the degenerate case at exactly a fillet's radius, as the hang below is, recorded here for the maintainer; 0.5 outward, or a fillet of r 2 at 1, is built.
- **The intersection join at exactly a fillet's radius** (a 20 cube, its bottom edges filleted r 3, its top removed, 3 inward) never returns in OCCT, nor in FreeCAD 1.1.3: the request's time limit ends it (`WorkerTimeout`, the worker replaced). **Settled (the maintainer, 2026-12-03): no refusal rule before OCCT; the time limit ends it,** and the shell's step keeps the hang for the session as a pattern's copies step keeps one (one rule for both, `Hang` in recompute.rs), off disk, `check` with `fresh` asking again, its suggestion what to try: "check with fresh (silico check --fresh) to ask the kernel again; if the shell hangs again, try the arc join, or a thickness other than a fillet's radius". Nothing is drafted for OCCT.
