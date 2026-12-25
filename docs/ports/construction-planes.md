# Construction planes

A plane of the model's own, placed from other geometry, for sketches, mirrors, and later a draft's neutral plane and a loft's sections: SolidWorks' Reference Geometry > Plane, Fusion's Construct > Plane, FreeCAD's PartDesign datum plane. docs/roadmap/m6-features.md puts it before loft, which needs it (place 6, open decision 9; M6 holds every feature, the maintainer's decision of 2026-12-12 on its open decision 1). This note says what FreeCAD 1.1.3 does, its edge cases as probed, the fixes in its history, the tests to port, and where SolidWorks and Fusion differ. Section 7 designs the `plane` type, where it's used, its frame, its refusals, and its rebuild; *Proposed steps* gives its rows for the M6 plan. **It changes the document's format** (a new type, a new form of a sketch's `plane`, and a mirror's `plane` taking it), and **its decisions are open** (*Decisions*, at the end), each with a recommendation.

## Sources

- **FreeCAD 1.1.3** (tag `1.1.3`, `145529fe74`), read from the maintainer's clone. A is `src/Mod/Part/App/Attacher.cpp`, AE `AttachExtension.cpp`, TA `src/Mod/Part/Gui/TaskAttacher.cpp`; line numbers are 1.1.3's. The datum itself is `src/Mod/PartDesign/App/DatumPlane.cpp` and `DatumFeature.cpp`.
- **FreeCAD's main** at `876271d660`, the history's baseline; 1.1 branched at `af2d42a4aa` (2025-11-13). A commit is "in 1.1.3" when it's an ancestor of the tag, or a named backport.
- **The oracle, FreeCAD 1.1.3,** run headless on the CI VM (`.pixi/envs/oracle/bin/freecadcmd`) on probe scripts of 2026-12-12: datum planes in every mode this note takes, on a pad 20 × 20 × 10 (x 0 to 20, y 0 to 20, z 0 to 10, volume 4000, its top `Face6`, its front `Face1` at y = 0), sketches and pads on them, and a mirror about one. A claim marked *(1.1.3)* was observed there; its numbers are in section 2's table.
- **SolidWorks' and Fusion's help,** read on 2026-12-12 into docs/ux/solidworks.md (§5, *Reference planes*) and docs/ux/fusion.md (*Construction planes*), each page cited there.
- docs/ports/attacher.md (FreeCAD's `FlatFace`, and F1 and F2, the frame Silico gives a sketch on a face), docs/design/m6.0-patterns.md (an edge's direction from its start to its end, decision 3; a mirror's plane), docs/design/m3.6-sketch-features.md (S6's axis rules), and crates/silico-core's `document::Plane`, `face_plane`, and `document::pattern`.

## 1. What FreeCAD 1.1.3 does

**The object.** `PartDesign::Plane` is a `Part::Datum` with `AttachEnginePlane` (`DatumPlane.cpp:61`). Its shape is an infinite face, `gp_Pln((0,0,0), +Z)`, moved by its `Placement` (:66–70); its normal is `Placement` applied to +Z (:75–81). `AttachEnginePlane` reuses the 3D engine's modes and calculation, adding only a 2e-7 precision (A:2349–2382). Only modes with a reference list are enabled (A:550–557).

**Its size is display only.** `ResizeMode` (Automatic or Manual), `Length`, and `Width` (default 20) are outputs (`DatumPlane.cpp:47–59`). Automatic sizes the drawn rectangle to the body's visible features' box, padded (`ViewProviderDatumPlane.cpp:105–131`). Nothing in App reads the size: up-to-face, Draft, LinearPattern, and Mirrored use the infinite face or its normal and base point (`FeatureSketchBased.cpp:829–833`, `FeatureDraft.cpp:235–239`, `FeatureLinearPattern.cpp:407`, `FeatureMirrored.cpp:115`).

**The frame, for every mode below** (A:324–435, `placementFactory`), then the offset (A:2299):

1. The mode gives an origin, a normal n, and sometimes an x.
2. **x left unset takes the "Y vertical" rule** (A:351–367): x = Ẑ × n, or, where |Ẑ × n| < 1e-7, x = sign(n_z)·X̂. y = n × x, so y points up for any normal that isn't vertical. Only `FlatFace` uses attacher.md's legacy table instead.
3. **`MapReversed`** ("Flip sides") applies `ZReverse` and `XReverse`: n and x flip, y stays (A:420–423).
4. **`AttachmentOffset`** is then applied in the attached frame (`plm *= offset`, `Placement::multRight`): its translation runs along the attached x, y, and n, after the flip, and its rotation turns about the attached origin. An offset plane is `AttachmentOffset.Base.z`; an angled plane is an offset rotation. The dialog's rows are "In X-direction" to "Around Z-axis", bound to `setYawPitchRoll` (TA:729–737).

**The modes this note takes** (references A:1214–1307; the calculations A:1381–2279):

| Mode | References | Origin, n, x | Errors |
|---|---|---|---|
| `FlatFace` | A planar face, or a whole datum or origin plane | As attacher.md has it: n the face's normal, x from the legacy table in the support's axes, the origin the support's origin projected. On a datum plane, the datum's own placement | "No planar face" |
| `ObjectXY`, `ObjectXZ`, `ObjectYZ` | A whole object with a placement | The object's axes: XY n = dZ, x = dX; XZ n = −dY, x = dX; YZ n = dX, x = dY (A:1433–1443) | "need either a conic section edge, or a whole object…" |
| `ThreePointsPlane` | 3 vertices, or a line and a vertex, or two lines (an edge gives both its ends) | n = v̂₀₁ × v̂₀₂, the two unit vectors from the first point; the origin the three points' centroid; x by Y vertical (A:1851–1939) | "some of 3 points are coincident. Can't make a plane" when \|p₁ − p₀\| or \|p₂ − p₀\| < 1e-7; "points are collinear. Can't make a plane" when \|v̂₀₁ × v̂₀₂\| < 1e-7, a sine; "less than 3 points are specified, cannot derive the plane." |
| `ThreePointsNormal` | The same | n = −(v₀₂ − v₀₁(v₀₂·v₀₁)), normalized: the first two points lie in the plane, the third gives its normal's side; the origin the third point projected | The same |
| `NormalToEdge` | An edge, or an edge and a vertex either way round | u = u₁ + `MapPathParameter`·(u₂ − u₁) (A:1738): **a fraction of the parameter range, not of the length**; [0, 1] for an infinite curve (A:1702–1707). n = −C′(u); x by Y vertical. The origin C(u), or, given a vertex, the point it projects to, or the vertex itself when it comes first (`576294d30f`) | "path curve derivative is below 1e-7, too low, can't align"; "projecting point onto curve failed." |

Also enabled, and not taken here: `Translate`, `ParallelPlane` (`417e6559b4`), `InertialCS`, `TangentPlane`, `FrenetNB`/`TN`/`TB`, `Concentric`, `RevolutionSection`, `Folding`, and the O-X-Y family. `Midpoint` is the dragger's, with no reference list.

**No angle mode.** FreeCAD has no plane through an edge at an angle to a plane. The datum plane of 2013 had `Offset` and `Angle` properties (a line, a plane, and an angle; and "tangent to a cylinder, parallel to a plane"); `9e440b955c` (2015-07) replaced them with the attacher, with no migration. An angled plane is now an offset rotation about the attached frame's own axes, so its hinge is wherever the mode puts the origin.

**The GUI's guess.** `UnifiedDatumCommand` takes the selection as references and applies `suggestMapModes`' best fit (`PartDesign/Gui/Command.cpp:87–175`): each candidate scores 1 plus, for each matched reference, its type's rank where that's 2 or more (FlatFace and Line 2, Circle 3), the first highest in enum order winning (A:437–548). A planar face gives `FlatFace`, a straight edge `NormalToEdge`, three vertices `ThreePointsPlane`, two lines `ThreePointsPlane`, a face and a vertex `TangentPlane`, a whole solid `ObjectXY`. With nothing selected the datum is `Deactivated`, at the identity. The dialog is the sketch's attachment dialog (TA), the best fit re-applied on each reference change.

**A datum plane as a support.** `FlatFace` on a whole datum plane takes the datum's placement exactly: a sketch on a datum sits at the datum's origin with its x *(1.1.3: a sketch on each of P1 and P2 below has the datum's placement, to the last digit)*. The first pad of such a sketch copies the datum's placement into the body's features (`ProfileBased::positionByPrevious`, `FeatureSketchBased.cpp:125–142`).

## 2. Edge cases, probed

FreeCAD 1.1.3, on the pad above. Origins and vectors as FreeCAD reports the datum's `Placement` (its origin, Rotation applied to +Z as n, to +X as x).

| Case | Mode and values | Origin | n | x |
|---|---|---|---|---|
| P1 | `FlatFace` on the top, offset z 5 | (0, 0, 15) | +Z | +X |
| P1r | The same, `MapReversed` | (0, 0, 5): the offset goes along the flipped normal | −Z | −X (y +Y) |
| P1n | `FlatFace` on the top, offset z −5 | (0, 0, 5) | +Z | +X |
| P10 | `FlatFace` on `YZ_Plane`, offset z 20 | (20, 0, 0) | +X | +Y |
| P12 | `FlatFace` on `XZ_Plane` | (0, 0, 0) | −Y | +X (y +Z) |
| P14 | `FlatFace` on the front face (n −Y), offset z 3 | (0, −3, 0) | −Y | +X (y +Z) |
| P15 | `FlatFace` on the top, offset (1, 2, 5) | (1, 2, 15) | +Z | +X |
| P2 | `FlatFace` on `XY_Plane`, offset z 15, rotated 30° about its x | (0, 0, 15) | (0, −0.5, 0.866025) | +X (y (0, 0.866025, 0.5)) |
| P13 | `FlatFace` on the top, rotated 30° about its x: a hinge on the front top edge | (0, 0, 10) | (0, −0.5, 0.866025) | +X |
| P3 | `ThreePointsPlane`, vertices (0, 0, 0), (20, 0, 10), (0, 20, 10) | (6.666667, 6.666667, 6.666667), the centroid | (−1, −1, 2)/√6 | (1, −1, 0)/√2, y (1, 1, 1)/√3 |
| P3o | The same points, the first two swapped | the centroid | (1, 1, −2)/√6 | (−1, 1, 0)/√2 |
| P3n | `ThreePointsNormal`, the same points | (4, 0, 2) | (0.182574, −0.912871, −0.365148) | (0.980581, 0.196116, 0) |
| P3z | `ThreePointsPlane`, three of the top's corners counter-clockwise from above | (6.666667, 6.666667, 10) | +Z | +X |
| P3zr | The same corners clockwise | the centroid | −Z | −X (y +Y) |
| P4 | `ThreePointsPlane` on three collinear sketch points | Invalid: "AttachEngine3D::calculateAttachedPlacement: points are collinear. Can't make a plane" | | |
| P4b | Two of the three points one | Invalid: "…some of 3 points are coincident. Can't make a plane" | | |
| P5 | `NormalToEdge`, the top's front edge (0, 0, 10)–(20, 0, 10), `MapPathParameter` 0.25 | (5, 0, 10) | (−1, 0, 0) | (0, −1, 0) (y +Z) |
| P5v | The same edge and the vertex (20, 0, 10), the vertex first | (20, 0, 10) | (−1, 0, 0) | |
| P5z | `NormalToEdge`, the vertical edge (20, 20, 0)–(20, 20, 10), 0.5 | (20, 20, 5) | −Z | −X (y +Y) |
| P6 | `NormalToEdge` on a B-spline of degree 2, poles (0, 0), (1, 0), (10, 0), length 10, 0.5 | (3, 0, 0): the parameter's middle, not the length's (5) | | |
| P16 | `FlatFace` on `Face99`, which the pad hasn't | Invalid | | |

**Built on them** *(1.1.3)*: a 10 × 10 square sketched at the origin of P2 and padded 5 is 500.000000000 mm³, its centre of mass (0, −1.25, 17.165064) and its box (−5, −6.830127, 12.5) to (5, 4.330127, 21.830127): the sketch's frame is P2's placement. PartDesign `Mirrored` of the pad about P10 (a datum, as its `MirrorPlane`) is 8500 mm³ with P2's pad in the body (4000 · 2 + 500; two solids, since that pad floats), the first solid's centre of mass (20, 10, 5).

What the cases show:

- **An offset goes along the normal as flipped** (P1r): reversing a plane moves it to the other side.
- **The origin is wherever the mode puts it:** the face's projected origin (P1, P14), the offset translated in the frame (P15), the centroid (P3), the point on the edge (P5), the vertex (P5v). It's the frame a sketch on the plane takes.
- **Three points' normal follows their order** by the right-hand rule (P3, P3o, P3z, P3zr).
- **A normal to an edge points against the curve** (P5, P5z: −C′), at a fraction of its parameters (P6).
- **A missing face makes the datum Invalid** (P16), its dependents skipped (section 3).

## 3. When a reference goes

- **The datum** attaches at every recompute (AE:419–436), with the attacher's topological-naming recovery: the history, or the old index name, re-pointed only where the placement doesn't change (AE:368–377; A:1129–1199). Otherwise "AttachEngine3D: subshape not found", the datum keeps its last placement (set to the identity, restored on the throw, AE:354, 387–394), its recompute fails, and its dialog shows "Attachment mode failed: …" (TA:409).
- **What's built on it** (a sketch, a pad, a mirror) is in its in-list, so it's skipped and keeps its last shape *(inferred, as attacher.md's sketches)*.
- **A deleted support, or a deleted datum,** clears the link and throws `ExceptionCancel`: the object stands free at its last placement, with no error (A:1335–1337, AE:382–386).
- **The usual mitigation:** a sketch on a datum plane references the whole datum, not an element of it, so the sketch can't lose an element; the fragility moves to the datum's own references.

## 4. FreeCAD's history

The datum plane's files (`git log --follow`), and Attacher's, AttachExtension's, and TaskAttacher's commits that touch these modes (the `FlatFace`-only ones are attacher.md's).

| Commit | What and why | In 1.1.3 | What Silico takes |
|---|---|---|---|
| `5b3d5e6bd8` (2013-05) … `34acc5f8b4` (2013) | jrheinlaender's datum plane: references with `Offset` and `Angle`, "tangent to a cylinder, parallel to a plane", its orientation matched to the Sketcher's | Superseded | The angled plane as a method of its own, which FreeCAD dropped (decision 2) |
| `9e440b955c` (2015-07) | Datums made attachable (`AttachEngine3D`); the old calculation deleted, with no migration | Yes | |
| `40592e6055` (2015-07) | `placementFactory`, the Y-vertical default, [0, 1] for an infinite curve | Yes | Not the Y-vertical rule: F1's stored token (section 7.3) |
| `431373823d` (2016-04) | `AttachEnginePlane` split out: the same modes, its own captions | Yes | |
| `d6a3d1b140` (2016-04) | The offset applied twice in the line and point modes that reuse the 3D code | Yes | One rule, applied once |
| `576294d30f` (2017-09, #3175) | `NormalToEdge` and `TangentPlane`: a vertex given first is the origin, not the point on the curve. Broke files that relied on the old origin | Yes | The origin isn't the method's (F2): no such break can happen |
| `0f92c3e559` (2017-09) | The O-X-Y family | Yes | Not taken |
| `926b844409` (2017-10) | `superPlacement` renamed `AttachmentOffset`, still read under its old name (AE:492–496) | Yes | |
| `1f4ab25d9a` (2018-07), `3f0dca6387` (2018-08), `13ed4bc6e8` (2021-02, #4540) | `ResizeMode`, `Length`, `Width`; made outputs; a manual size restored from the file | Yes | No size in the file |
| `38df1ae742` (2018-09, #3439) | The datum's shape marked infinite | Yes | A plane is a plane, not a face |
| `7b23f6793c` (2022-01) | `TangentPlane`'s normal through `Tools::getNormal` | Yes | |
| `417e6559b4` (2024-05) | `ParallelPlane` | Yes | Not taken |
| `4066100a79` (2024-10, PR #18332) | `readLinks` stopped making origin planes `gp_Pln(org, n)`, whose x was OCCT's default from n, so `TangentPlane`'s x on an origin plane changed | Yes | |
| `b5b00f7aff` (2025-11, #24254, PR #24529), its expressions fixed by `3a405bbf6b` | `4066100a79` turned `TangentPlane` datums from 1.0 and earlier 90° (Yaw-Pitch-Roll (0, 64, 0) became (−64, 0, −90)); files from 1.0 and earlier get their offset, and its expressions, rewritten on load where the support's normal is nearest X or Y | Yes | A derived orientation that changed under existing files, so old files needed migrating: the reason the frame's x is a stored token (F1), never derived from the method |
| `506ece7419` = `e2660259ff` (backport) | `NormalToEdge`: a projection that fails throws instead of crashing on macOS | Yes | |
| `ecf918a780` (2026-04) | Origin planes by path (`Body.Origin.XY_Plane.`) match `ObjectXY` and `ParallelPlane` | Main only | |
| `414712cf9a` (#27667), `12bc1b9a95` (#28965) | OK refuses an attachment that fails; Cancel undoes a new datum | Main only | A plane that can't be placed is refused, never kept |
| `edb4b684d7`, `ff0a18d976`, `2bb00c9186` (2026-07 to 08) | `MidPlane`: n = n₁ ± n₂, the one whose bisector separates the faces' centres; the origin the centres' midpoint projected onto the bisector | Main only | Not taken; a later method (*Not in the first cut*) |
| `d45ff368a7` (2026-09) | `rescueDriftedElement`, a search with an adaptive tolerance for a lost element | Main only | Never: a lost reference is `reference_broken`, with candidates |

## 5. FreeCAD's tests

At 1.1.3. "Port" means a Silico test from the same setup, its values by hand.

| Test | What it does | Port |
|---|---|---|
| `TestDatum.py` `testXYDatumPlane` (71–80) | A datum `FlatFace` on the whole `XY_Plane`: \|n · Z\| = 1 | A plane offset 0 from `xy`: n = +Z exactly, d = 0 |
| `tests/src/Mod/PartDesign/App/DatumPlane.cpp` `attachDatumPlane` (49–68) | `suggestMapModes` on the body's XY plane returns OK | Not ported: no guessing of modes (decision 2) |
| `TestPad.py` `testSketchOnDatumPlane` (56–72) | A slot plate sketched on a datum on XY, padded: 6 faces | A sketch on a plane offset 0 from `xy`, padded: its faces, and its volume by hand |
| `TestPad.py` `testPadToShapeCase` (216–244) | A sketch on `XZ_Plane` offset 1 and turned 25° about its local Y, padded to a shape: 2.58787 | Not ported: up-to-shape isn't Silico's; its plane is an `angle` plane on `xz` about `z` |
| `TestDraft.py` `testSimpleDraft` (33–78) | A datum on `YZ_Plane` as the neutral plane: 1500 | With draft, whose neutral plane may name a plane |
| `TestHole.py` `testNoRefineHole`, `testRefineHole` (120–196) | A box attached with an offset (1, 0, 0) | Not ported: an offset primitive, not a datum |
| `TestLoft.py` `testPadOnLoftBetweenCones` (156–, 293–300) | A sketch on XY offset 20: the loft's top section | With loft: its top sketch on a plane offset 20 from `xy` |
| `tests/src/Mod/Part/App/Attacher.cpp` `TestAllModesBoundaries` (187–366) | Modes that don't fit a whole box (`FlatFace`, `ThreePointsPlane`, `NormalToEdge`, …) leave the object where it was | A plane `from` a solid feature's ID is refused by the gate; a plane needs a plane |
| `regression_tests.py` `test_TangentMode3_Issue24254` (131–186) | The `TangentPlane` migration | Not ported: no tangent planes; its lesson is decision 3's |
| `TestPartDesignGui.py` `testDefaultColor` (409–441) | A datum's colour | Not ported (GUI) |
| Main only: `testMidPlane*` | Mid planes | With a mid plane, if one is taken |

No datum plane appears in `TestPocket`, `TestPipe`, `TestSketcherSolver`, or TNP's tests (TNP's `Part::Plane` is the primitive).

## 6. SolidWorks and Fusion

Both are written into docs/ux (solidworks.md §5, *Reference planes*; fusion.md, *Construction planes*). In short:

- **SolidWorks** builds a plane from up to three references, each with a constraint (Offset distance, At angle, Coincident, Perpendicular, Parallel, Tangent, Mid Plane, …), and "creates the most likely plane based on the entity you select". *At angle* is "through an edge, axis, or sketch line at an angle to a cylindrical face or plane": a line in the plane is the hinge, and a line parallel to it moves the plane onto the line. *Flip Normal* flips the normal. A plane normal to a curve is *Perpendicular* with a point; three points were a type of their own before 2010 (`swRefPlaneThreePoint`).
- **Fusion** has a command per method, all in one *Construction Geometry* dialog, *Type* Plane and its *Method*: Offset, At Angle ("a linear edge or axis that will lie on the plane"), Tangent, Midplane, Through Two Edges, Through Three Points, Perpendicular, and Along Path (Proportional "of the path length", Absolute, or To Object). Most take an *Offset* "from its computed position", saved with the feature.
- **Neither help says** which way a normal points by default, which side a positive offset goes, or what a plane does when its reference is deleted.

## 7. What Silico does

### 7.1 The document

**`plane`,** a feature that makes a plane and no solid: like a sketch, it consumes nothing and is consumed by nothing (D2), and a feature after it may name it. After `id`, `type`, `v`, `name`, and `suppressed` where it's true, it writes `method` and `reversed`, each required and always written (D6), then `note` where it has one. It has no `fingerprint`: there's no solid to measure, and its users' fingerprints change if it moves.

| Field | What it holds | Rule |
|---|---|---|
| `method` | One of the four objects below, `type` first, as Fusion's *Method* | Its own fields, each required and always written |
| `reversed` | `true` or `false` | Flips the plane's normal, and only that: the plane stays where it is (SolidWorks' *Flip Normal*; decision 4) |

The methods, as Fusion names them:

| `method.type` | Its fields | The plane |
|---|---|---|
| `offset` | `from`, a plane reference (section 7.2); `distance`, a length from −1,000,000 to 1,000,000 mm | Parallel to `from`, `distance` along `from`'s normal (against it when negative), and 0 allowed: a plane on `from` (SolidWorks' Coincident) |
| `angle` | `from`, a plane reference; `hinge`, an origin axis (`x`, `y`, `z`) or a straight edge by its stable name, lying in `from` or parallel to it; `angle`, an angle above −180° and below 180° | Through the hinge's line, at `angle` to `from`, turned right-handed about the hinge's direction (SolidWorks' At angle, both cases) |
| `three_points` | `points`, three vertices by their stable names, each once | Through the three points, its normal by the right-hand rule on their order (FreeCAD's) |
| `normal_to_edge` | `edge`, a straight or circular edge by its stable name; `at`, a proportion of the edge's length from its start, from 0 to 1 | Square to the edge at that point, its normal along the edge (decision 5) |

- **Numbers:** `distance` is a length and `angle` an angle, as the document has them. `at` is a new kind of number, a proportion, a plain number with at most nine decimals; the helix's `turns` takes the same kind (decision 6).
- **An edge's start and direction** are its curve's, as `describe` gives them (docs/ports/patterns.md, decision 3, *Edges*). A pad's or pocket's side edge starts where its sweep starts, at `length`'s end on `two_sides`. So changing the feature to or from `two_sides`, or its `reversed`, moves an `at` to the edge's other end and turns an `angle` the other way.
- **No size, no colour, and no visibility** in the file: the app draws a plane at the model's box, padded, as SolidWorks' automatic sizing does ("5% larger than the bounding box"); FreeCAD's size is display only too (section 1). Hiding is the app's, as an origin plane's is.
- **Canonical form** (D7): the feature holds an object, so its members are written one to a line, `method` on its line.

Three planes: 20 above `xy`; through the pad's front top edge at 30° to its top; and square to that edge a quarter along it.

```json
{
  "id": "w0000001",
  "type": "plane",
  "v": 1,
  "name": "Lid plane",
  "method": {"type": "offset", "from": "xy", "distance": 20},
  "reversed": false
}
```

```json
{
  "id": "w0000002",
  "type": "plane",
  "v": 1,
  "name": "Ramp plane",
  "method": {"type": "angle", "from": "p0000001.pad.Face(G s0000001.sketch.Face1)", "hinge": "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)", "angle": 30},
  "reversed": false
}
```

```json
{
  "id": "w0000003",
  "type": "plane",
  "v": 1,
  "name": "Section",
  "method": {"type": "normal_to_edge", "edge": "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)", "at": 0.25},
  "reversed": false
}
```

(The names are a pad's as M3.6's S4 writes them: `p0000001.pad.Face(G s0000001.sketch.Face1)` its top, and `p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)` the top edge over the outline's front line, `na000001`, from (0, 0) to (20, 0) on `xy`.)

### 7.2 Plane references, and where a plane is used

**A plane reference** is one string, read in this order:

1. an origin plane's word, `xy`, `xz`, or `yz`, its normal D6's (+Z, −Y, +X) and through the origin;
2. a `plane` feature's ID, eight characters with no dot, of a plane before this feature;
3. a planar face by its stable name, found in the live solids at this feature's place, as a face sketch's face is (attacher.md, *How a rebuild places it*), its normal the face's outward one.

An ID and a name can't be mistaken: every name has a dot, and no ID has one. A plane's own ID, an ID of another kind of feature, or one after this feature is refused by the gate (section 7.5).

**Where a plane is used:**

- **A sketch's `plane`** gains a third form beside an origin plane's word and the face plane: `{"feature": "w0000001", "x": "+x", "reversed": false}`, those three keys in that order, each always written, as the face plane's are. It's placed exactly as a sketch on a face whose plane is the plane's: F1's x, the stored token projected; F2's origin, the global origin projected; `reversed` flips n and x and keeps y (section 7.3). `add_feature` may leave out `x`, and gets the plane's `default_x`, F1's table for its normal, as a face's.
- **A mirror's `plane`** takes a plane's ID beside an origin plane and a planar face's name (`"plane": "w0000001"`), and mirrors about it as about a face: m6.0-patterns.md mirrors about a face's plane through n(n·p), which is n·d here. A mirror has no side, so the plane's `reversed` changes nothing for it.
- **A draft's `neutral`** takes a plane's ID too (`"neutral": "w0000001"`, Fable's D7, docs/ports/draft.md, section 7.13), and drafts about it as placed, through n·d, its normal n the pull: unlike a mirror's, the side matters, so the plane's `reversed` turns the pull round. Its step key holds the plane's n and d by their bits, as a mirror's does, and a plane past a kilometre on an axis is refused as its `neutral`, since the kernel's draft takes no point further out.
- **Later:** a loft's sections (through their sketches), and a pattern's direction as a plane's normal (*Not in the first cut*).

A plane on a plane on a face is allowed, to any depth; each level is placed in the rebuild's rounds (section 7.4).

### 7.3 The frame

**A plane is a normal and an offset:** a unit n and a number d, the plane being every point x with n·x = d. That's all the model keeps of it. Nothing about the method's own points (FreeCAD's centroid, its point on the edge, its offset origin) is kept, so no frame depends on how the plane was made.

**A sketch on it** takes F1 and F2 from n and d exactly as a sketch on a face does (attacher.md, *What Silico does*): origin o = n·d, the global origin projected; x the stored token's axis projected onto the plane; y = n × x; `reversed` flips n and x. So a sketch on a plane offset 0 from a face sits exactly where a sketch on that face does.

**Each method's n and d,** then `reversed` (n ← −n, d ← −d):

- **The references' own:** an origin plane's n is D6's and d = 0; a face's n is its outward normal, as `describe` gives it, and d = n·p for the plane's own location p (attacher.md: the location, not the centroid, which lies on the plane only to rounding); a plane's are its n and d, `reversed` included.
- **`offset`:** n = n_from, d = d_from + `distance`. The distance runs along `from`'s normal whatever this plane's `reversed`, so flipping the plane never moves it (decision 4).
- **`angle`:** h, the hinge's unit direction: an origin axis's +X, +Y, or +Z; an edge's from its start to its end, as `describe` gives them in its curve's own order, the rule patterns took (m6.0-patterns.md, decision 3). q, a point on the hinge's line: the origin for an origin axis, the edge's start for an edge. h must lie in `from` or parallel to it: |h · n_from| ≤ 1e-7, a sine. h is then made square to n_from exactly (h ← (h − n_from(n_from·h)) / \|…\|), and n = cos A · n_from + sin A · (h × n_from), n_from turned right-handed about h by A (Rodrigues' formula, with h · n_from = 0), made a unit again, and d = n · q. The turn is a unit only to its rounding, and a plane at an angle to one at an angle drifts further, so eleven planes 40° apart ended 4.5 ulps short of a unit, past the 4ε a mirror's normal is held to, and the mirror about the last was refused (R8-H, M6's review): made a unit, every method's normal is one normalization from exact, as FreeCAD's `gp_Dir` makes a datum's. So the plane holds the hinge's line, at A to `from`: SolidWorks' "rotates around the selected line" when the hinge lies in `from`, and "moves to the parallel line and rotates around the line" when it's parallel. A = 0 gives the plane parallel to `from` through the hinge.
- **`three_points`:** p₀, p₁, p₂, the vertices' points as `describe` gives them. n = (p₁ − p₀) × (p₂ − p₀), normalized, the right-hand rule on their order (FreeCAD's normal; its unit vectors first change the length, not the direction); d = n · p₀. The origin is F2's, not FreeCAD's centroid.
- **`normal_to_edge`:** the point p at the proportion t of the edge's length from its start, and the edge's unit tangent τ there, toward its end. A line: p = s + t(e − s), τ = (e − s)/\|e − s\|. A circle or an arc (centre c, unit normal a, as `describe` gives them, its curve running right-handed about a): its sweep φ is its length over its radius (2π for a whole circle, whose start is its end), p = c + cos(tφ)(s − c) + sin(tφ) a × (s − c), the start turned about a by tφ (Rodrigues' formula without its term along a, (a · (s − c))(1 − cos tφ) a, which moves p only along a, so the plane, n being square to a, sees none of it, whatever part of s − c lies along a (only the description's rounding gives it any)), τ = a × (p − c), normalized. n = τ, d = n · p. For a line and a circle, the proportion of length is FreeCAD's proportion of parameter; for other curves they differ (P6), and other curves wait (decision 5).

**Worked against FreeCAD** (section 2), and by hand beyond it: Silico's n and d, then the frame a sketch with no `x` given takes, F1's default token projected (its origin n·d, x, and y = n × x), each written from closed forms (√2, √3, √5, √6, √30, and sin and cos of 22.5°), never through the code's own arithmetic:

| Case | n, d | Origin; x; y | FreeCAD 1.1.3 | The same plane? |
|---|---|---|---|---|
| `offset` 5 from the top (P1) | +Z, 15 | (0, 0, 15); +X; +Y | (0, 0, 15), +Z, x +X | Yes, and the same frame |
| The same, `reversed` (P1r) | −Z, −15: z = 15, flipped | (0, 0, 15); +X; −Y | z = 5, −Z, x −X | No: FreeCAD's offset follows the flip (decision 4) |
| `offset` 20 from `yz`, `reversed` (P10r) | −X, −20: x = 20, flipped | (20, 0, 0); −Y (n·dX < 0, so the token is `-y`); +Z | not probed | The table read for the plane's own n, not the unreversed one, which would give +Y and −Z |
| `offset` −5 from the top (P1n) | +Z, 5 | (0, 0, 5); +X; +Y | z = 5, +Z | Yes |
| `offset` 20 from `yz` (P10) | +X, 20 | (20, 0, 0); +Y; +Z | (20, 0, 0), +X, x +Y | Yes, and the same frame |
| `angle` 30° from the top about its front top edge, from (0, 0, 10) to (20, 0, 10) (P13) | (0, −1/2, √3/2), 5√3 = 8.660254 | (0, −4.330127, 7.5); +X; (0, √3/2, 1/2) | (0, 0, 10), the same n, x +X | Yes; the origins differ, F2's against FreeCAD's |
| The same, `reversed` | (0, 1/2, −√3/2), −5√3 | (0, −4.330127, 7.5); +X; (0, −√3/2, −1/2) | | |
| `angle` 30° about the top's back edge, (0, 20, 10) to (20, 20, 10) | (0, −1/2, √3/2), 5√3 − 10 = −1.339746 | (0, 0.669873, −1.160254): the hinge's line moves the plane; +X; (0, √3/2, 1/2) | | |
| `angle` 30° about the front top edge run the other way, (20, 0, 10) to (0, 0, 10) | (0, 1/2, √3/2), 5√3: h = −X turns it the other way | (0, 4.330127, 7.5); +X; (0, √3/2, −1/2) | | |
| `angle` 30° from the top about the origin axis `x`, parallel to it, 10 below | (0, −1/2, √3/2), 0: the plane holds the x axis, not the top's edge above it (SolidWorks' "moves to the parallel line") | (0, 0, 0); +X; (0, √3/2, 1/2) | | |
| `three_points` (0, 0, 0), (20, 0, 10), (0, 20, 10) (P3) | (−1, −1, 2)/√6, 0 | (0, 0, 0); (5, −1, 2)/√30; (0, 2, 1)/√5 | the centroid, the same n | Yes; the centroid lies on it: (−20/3 − 20/3 + 40/3)/√6 = 0 |
| The same, the first two swapped (P3o) | (1, 1, −2)/√6, 0 | (0, 0, 0); (5, −1, 2)/√30; (0, −2, −1)/√5 | the same n | Yes |
| `three_points`, the top's corners (0, 0, 10), (20, 0, 10), (0, 20, 10) (P3z) | +Z, 10 | (0, 0, 10); +X; +Y | the centroid (6.666667, 6.666667, 10), +Z | Yes |
| `normal_to_edge` the top's front edge at 0.25 (P5), its start (0, 0, 10) | +X, 5 | (5, 0, 0); +Y; +Z | (5, 0, 10), −X | The same plane, the other normal (decision 5) |
| `normal_to_edge` at 0.25 on the top front edge of a pad of a rectangle (10, 0) to (30, 20), from (10, 0, 10) to (30, 0, 10) | +X, 15: the start counts | (15, 0, 0); +Y; +Z | | |
| `normal_to_edge` at 0.25 on a quarter arc centred (30, 0, 0) about +Z, from (40, 0, 0) to (30, 10, 0) | (−sin 22.5°, cos 22.5°, 0) = (−0.382683, 0.923880, 0), −30 sin 22.5° = −11.480503, through p = (30 + 10 cos 22.5°, 10 sin 22.5°, 0) = (39.238795, 3.826834, 0) | (4.393398, −10.606602, 0); (−cos 22.5°, −sin 22.5°, 0); +Z (the token `-x`, n nearest +Y) | | |

**F1's default x on a plane** is F1's table for n. On the angled plane above, n is nearest +Z (|n_z| = 0.866), so the token is `+x` and x = +X exactly (+X lies in the plane): the same x as FreeCAD's P13, and a square sketched at the frame's origin and padded 5 has its centre at n·d + 2.5n = (0, −5.580127, 9.665064) where FreeCAD's sits at (0, −1.25, 12.165064), the same distance from the plane through the hinge, 2.5, along the same n. On P3's plane, n's largest component is z, so the token is `+x`, x = (+X − n(n·X)) normalized = (5, −1, 2)/√30.

### 7.4 The rebuild

**No kernel request.** A plane is arithmetic in the core from what `describe` already reports: a planar face's normal and location (M5.9), an edge's curve, ends, centre, normal, and radius (`EdgeDescription`), and a vertex's point. So no worker runs for a plane, and no stress entry or determinism reference moves. Every number is f64 arithmetic in a fixed order, with angles through `libm` as patterns' are, so it's the same on both platforms.

**In rounds,** as face sketches are (attacher.md, *In rounds*; M5.9):

- A plane whose references are all origin planes, or planes placed so, is placed before the first step is planned.
- A plane that names a face, an edge, or a vertex waits until the live solids it can come from are built and described, as a face sketch does, and is placed ahead in the round that finds them (M5's A13-M1); a plane on it is placed in the same look, since placing it needs no kernel. A sketch on a plane is placed as soon as its plane is.
- What finds nothing is refused only when every live solid at the plane's place has settled, so its candidates are the same whichever thread finishes first.

**Keys.** A sketch's faces step holds its frame by its bits, never the face's or the plane's name (attacher.md, *The key*), so a sketch on a plane needs nothing new, and an edit that moves the plane moves the key. **A mirror's step key** today holds its `plane` as written (m6.0-patterns.md, M6.3); with a plane's ID that would miss a moved plane, so a mirror about a plane holds the plane's n and d by their bits in its key line, as the faces step holds a frame. A mirror about an origin plane or a face keeps its key line byte for byte.

**`timeline`** shows a plane as a feature with no solid: its inputs the features its references name, its health built (placed), failed, or blocked. **Suppressing** a plane suppresses what uses it (sketches on it, planes on it, mirrors and drafts about it, and what they make), as M5.1's dependents. **Removing** a plane something uses is refused, naming both, as a sketch's removal is (A9); **moving** it after a user, or before a feature its references name, is refused as a cycle.

**The `plane` read** (decision 7), a published read on the session's read lane, answered from the model's kept data, asking no worker: the plane's n and d, its frame for drawing (origin n·d, its `default_x` token, x and y), and `placed` null with the refusal in `plane_problem` when it wasn't placed, as `sketch` reports a face sketch's plane (`plane` is the request's field and the result's ID, as `sketch` and `pattern` name theirs). The app draws and picks planes from it, and an agent can check where a plane landed before sketching on it. A plane that isn't one, or is suppressed, is refused, naming `plane`, as `sketch` and `pattern` refuse theirs.

Its examples (`commands/examples/plane/`), on a document of a sketch `s0000001`; P10r, `offset` 20 from `yz` `reversed`, as `w0000001`; a plane `w0000002` offset 1000000 from `xy`, and `w0000003` offset 1000000 from it, past the reach; and a plane `w0000004` offset 5 from `xy`, suppressed. The request, P10r read (its values section 7.3's table's), `w0000003` read, and the refusals of `s0000001` and `w0000004`:

```json
{"session": "s1", "model": "current", "plane": "w0000001"}
```

```json
{
  "plane": "w0000001",
  "placed": {"normal": [-1, 0, 0], "offset": -20, "origin": [20, 0, 0], "default_x": "-y", "x": [0, -1, 0], "y": [0, 0, 1]},
  "plane_problem": null
}
```

```json
{
  "plane": "w0000003",
  "placed": null,
  "plane_problem": {"code": "invalid_input", "message": "plane w0000003 is 2000000 mm from the model's origin: past √3 · 1e6 mm (a kilometre on each axis), as far as a sketch's plane may be", "feature": "w0000003", "elements": [], "elements_total": 0, "parameter": "method", "cause": null, "suggestion": "build the plane nearer the model's origin", "candidates": [], "ranking": [], "advice": null}
}
```

```json
{"code": "invalid_input", "message": "s0000001 is a sketch, not a construction plane", "feature": null, "elements": [], "elements_total": 0, "parameter": "plane", "cause": null, "suggestion": "name a construction plane of the document, by its ID", "candidates": ["w0000001", "w0000002", "w0000003", "w0000004"], "ranking": [], "advice": null}
```

```json
{"code": "invalid_input", "message": "w0000004 is suppressed, so it isn't placed", "feature": "w0000004", "elements": [], "elements_total": 0, "parameter": "plane", "cause": null, "suggestion": "unsuppress w0000004 first (suppress_feature with suppressed false), or name a plane that isn't suppressed", "candidates": [], "ranking": [], "advice": null}
```

### 7.5 Refusals

No error code is added. Each example is one member of an envelope's `errors`, in the error contract's shape (M4.1 section 2).

**The gate,** each `invalid_input` naming the feature and the field:

| Refusal | Parameter | Source |
|---|---|---|
| A `method.type` not one of the four, or a field missing or extra | `method`, `method.<field>` | D6 |
| A plane reference that's no origin plane, no plane feature's ID, and no name (`x`, an origin axis, included) | `method.from` | m6.0's mirror plane |
| An ID of a feature that isn't a plane, of this plane, or of a plane after this one | `method.from` | FreeCAD's `TestAllModesBoundaries`: a whole solid makes no plane |
| A name of an edge or a vertex as `from`; of a face or a vertex as `hinge` or `edge`; of a face or an edge in `points` | the field | M2.8's kinds |
| A stored name whose maker comes after this feature | the field | M2.8: a cycle |
| A `distance` past a kilometre either way | `method.distance` | the model's reach (`MAX_LENGTH`) |
| An `angle` of −180° or less, or 180° or more | `method.angle` | One spelling a plane: 180° is 0° `reversed` |
| An origin axis as `hinge` that's square to an origin plane `from` (`z` from `xy`) | `method.hinge` | Known without building |
| `points` not three, or a name twice | `method.points` | FreeCAD's "some of 3 points are coincident" |
| An `at` below 0 or above 1, or with more than nine decimals | `method.at` | Fusion's Proportional |

**The rebuild,** naming the plane; what uses a refused plane is blocked on it (M2.4):

| Refusal | Code | Parameter | Source |
|---|---|---|---|
| A name that finds nothing, or finds by an unstable name | `reference_broken`, with candidates | the field | M2.8 |
| A `from` face OCCT doesn't type as a plane | `reference_broken`, the live solids' planar faces as candidates | `method.from` | attacher.md, as a face sketch's |
| A `hinge` edge that isn't straight; an `edge` that's neither straight nor circular | `invalid_input` | the field | m6.0's references of the wrong kind; decision 5 |
| A hinge that crosses `from`: \|h · n_from\| above 1e-7 | `invalid_input` | `method.hinge` | SolidWorks' two cases, and no third |
| Two of the three points within 1e-7 mm | `invalid_input` | `method.points` | FreeCAD's "coincident" (P4b), by distance |
| Three points on one line: the triangle's least height, twice its area over its longest side, at most 1e-7 mm | `invalid_input` | `method.points` | FreeCAD's "collinear" (P4), by distance, not FreeCAD's sine (decision 9) |
| A plane more than √3 · 1e6 mm from the origin (the length of n·d, measured as a frame's origin is) | `invalid_input` | `method` | a face sketch's reach (`MAX_FRAME_ORIGIN`) |
| A referenced solid's feature failed or blocked | blocked | | M2.4 |

Three points on one line:

```json
{"code": "invalid_input", "message": "plane w0000004's three points lie on one line: the triangle they make is 2e-9 mm high at most, within 1e-7 mm, so no one plane passes through them", "feature": "w0000004", "elements": ["p0000001.pad.Vertex(…)", "p0000001.pad.Vertex(…)", "p0000001.pad.Vertex(…)"], "elements_total": 3, "parameter": "method.points", "cause": null, "suggestion": "name a point off the line through the other two", "candidates": [], "ranking": [], "advice": null}
```

A hinge that crosses its plane:

```json
{"code": "invalid_input", "message": "plane w0000002's hinge crosses its plane at 90°: a hinge must lie in the plane it's measured from or run parallel to it", "feature": "w0000002", "elements": ["p0000001.pad.Edge(…)"], "elements_total": 1, "parameter": "method.hinge", "cause": "the sine of the angle between them is 1, past the 1e-7 a hinge may cross by", "suggestion": "name an edge of the face, or one parallel to it; for a plane square to the edge, use normal_to_edge", "candidates": [], "ranking": [], "advice": null}
```

A plane after the one it's built on:

```json
{"code": "invalid_input", "message": "method.from, \"w0000009\", is Datum B, a plane after this one: a feature may use only features before it", "feature": "w0000002", "elements": [], "elements_total": 0, "parameter": "method.from", "cause": null, "suggestion": "move Datum B before this plane, or build this plane on another", "candidates": [], "ranking": [], "advice": null}
```

(Each `…` stands for a whole name, written out in the error.)

### 7.6 Names

**None, and no scheme change.** A plane has no faces, edges, or vertices: it's referenced by its ID, as a sketch is, never by an element's name. A sketch on it names its elements from its own IDs (S4), so a pad of it is named as any pad: nothing in a name says what the sketch sits on, as nothing says so of a sketch on an origin plane. The naming scheme stays where it is.

What changes is the document's schema: the type, the sketch's third plane form, a mirror's plane taking an ID, and the proportion (section 7.1). An older Silico refuses a document with a `plane` in it, naming the type, which is right.

### 7.7 Not in the first cut

Each is a method or a field added later without changing these:

- **More methods:** Fusion's Midplane (FreeCAD's main-only `MidPlane`), Tangent, Through Two Edges, Perpendicular, and Along Path's Absolute and To Object; SolidWorks' Parallel through a point, Project, and Parallel to screen; FreeCAD's `NormalToEdge` at a vertex, `FrenetNB` and its kin, and the O-X-Y family.
- **An *Offset* on every method,** Fusion's: an angled plane offset along its own normal is an `offset` plane on it today.
- **`normal_to_edge` on other curves** (an ellipse, a B-spline, a helix's edge), which needs the kernel to measure a length along a curve (decision 5).
- **Sketch points** as `three_points`' points, and as a hinge, a sketch's line.
- **A plane as a pattern's direction** (its normal). (A draft's neutral plane takes one since D7, section 7.2.)
- **SolidWorks' *Number of planes*.**

### 7.8 Tests and hand values

All in mm and mm³, by hand.

- **Frames:** each row of section 7.3's table, n, d, and the frame's origin, x, and y, exactly where the arithmetic is exact (offsets of origin planes, P3z), and elsewhere each unit vector's components within 4ε relative, and d and each component of the origin within 4ε · Σⱼ|nⱼqⱼ|, absolute, the sum of the absolute terms d = n·q is computed from (10 + 5√3 = 18.660254 on the back-edge row, whose d = −10 + 5√3 cancels to 12 to 16 ulps of its own value, and its origin's y and z to 6 and 10 ε, in a plain implementation), the expected values written as literals or closed forms, never computed through the code's own trigonometry; a plane offset 0 from `xy` is n +Z, d 0 (`testXYDatumPlane`). A sketch's own `reversed` on a reversed plane flips n and x back: on P13's plane reversed, a sketch `reversed` has n (0, −1/2, √3/2), x −X, y (0, −√3/2, −1/2).
- **A plane on a plane:** offset 10 from a plane offset 20 from `xy` is z = 30. With the first `reversed`, the first stays at z = 20 (n −Z, d −20), and the second, 10 along the first's normal as flipped, is n −Z, d −10: the plane z = 10. So flipping a plane moves nothing of its own, and moves what's offset from it, as flipping a face sketch turns its pad: both cases are tests.
- **Sketches on planes,** by a profile no turn about n leaves alone: a rectangle (0, 0) to (10, 4) on P13's plane, padded 5: 200, its centre (5, −3.848076, 10.665064) = o + 5x + 2y + 2.5n, its box (0, −6.830127, 7.5) to (10, −0.866025, 13.830127); on the same plane `reversed`, its centre (5, −4.812178, 4.334936), its box (0, −7.794229, 1.169873) to (10, −1.830127, 7.5); `testSketchOnDatumPlane`'s slot plate on a plane offset 0 from `xy`, padded: the same solid as on `xy`, byte for byte.
- **A mirror about a plane:** the 4000 pad mirrored whole (`copies: solid`) about a plane offset 20 from `yz`: 8000, one solid, its centre (20, 10, 5); with the plane's distance changed to 19, the mirror's step key moves and the copy overlaps the pad by 2 · 20 · 10: 7600, its centre (19, 10, 5); and about the plane offset 20 `reversed`, 8000 and (20, 10, 5) again, since a mirror has no side.
- **`normal_to_edge`:** the table's three rows (a line starting at the origin's plane and one that doesn't; a quarter arc off the origin, so neither its centre nor its sweep can be dropped); and on a whole circle of a revolve (radius 10 about z, its start at (10, 0, 0)) at 0.25, the plane through (0, 10, 0) with n (−1, 0, 0) if its curve runs right-handed about +Z.
- **References:** a plane offset 5 from the pad's top is found again after the pad's length changes from 10 to 12 (z = 17); a plane offset from a side face, `p0000001.pad.Face(G s0000001.sketch.Edge.na000002)`, is `reference_broken`, nothing taken for it, once that line is deleted from the sketch and another drawn in its place, and everything on the plane is blocked. It has no candidates, as a fillet's edge named by a deleted line has none (M2.8): the new side's name shares no source with the old one's, and only an element numbered by its kind has a nearest.
- **Refusals:** each of section 7.5's, with its message, from the gate and the rebuild; collinear points by distance: (0, 0, 0), (10, 0, 0), (20, 5e-8, 0) refused (its least height 2.5e-8), and (20, 3e-7, 0) taken (1.5e-7).
- **Rounds:** a plane on a plane on a face of a pad of a sketch on a face rebuilds in the same rounds, and to the same bytes, in any thread order.
- **The oracle** (`tests/oracle/planes.silico`, protected, added by the maintainer): each method built by FreeCAD 1.1.3 as a `PartDesign::Plane` (`FlatFace` with `AttachmentOffset` for `offset` and `angle`, `ThreePointsPlane`, `NormalToEdge` with `MapPathParameter`), with `MapReversed` set where Silico's normal is the other way; and each sketch on a plane attached `FlatFace` to the datum, with an `AttachmentOffset` that moves it only within the plane (a translation in x and y and a turn about z), which the harness checks, so the sketch landing on the same frame proves the planes coincide. That offset is written in the case by hand, from section 7.3's frame worked by hand for the case, never read from Silico's model, so the oracle checks Silico's origin and x as well as n and d. Then padded, and compared as every sketch-feature case is. Each plane's note and each sketch-on-a-plane's note ends with its attachment, `FreeCAD: offset X Y Z; axis X Y Z; angle A; reversed false.` (silico-oracle's `Attachment`), and the harness refuses a plane or a sketch on one whose note gives none, and a sketch's that leaves its datum's plane, from the note and again in FreeCAD's build. FreeCAD's frames, from its `Attacher.cpp`: `FlatFace` on a face or a datum takes the face's normal, turned round where OCCT holds the face reversed (so its outward one, as Silico's), and the support's own x by the legacy rule (F1's table, on the support's axes) and its origin the support's origin projected onto the plane; `ThreePointsPlane` the points' centroid and `NormalToEdge` the point on the edge, each with Y vertical's x (Z × n, or (1, 0, 0) n_z when n is ±Z), `NormalToEdge`'s normal the tangent reversed; and `MapReversed` turns z and x round before the `AttachmentOffset`, which is applied in the frame it gives.

## Proposed steps

For the M6 plan's table; the numbers are given when the rows are merged into docs/roadmap/m6-features.md. Planes come before loft, which needs them; they need nothing of loft or sweep.

| Step | Needs | Builds | Done when |
|---|---|---|---|
| Planes 1: the type and the gate | This note's decisions taken; M5.9 | **The type:** `plane`, with `method` (`offset`, `angle`, `three_points`, `normal_to_edge`) and `reversed`, read exactly and written in canonical form (section 7.1); the proportion number, shared with the helix's turns (decision 6). **Its uses:** a sketch's `plane` taking `{"feature", "x", "reversed"}`, and a mirror's `plane` taking an ID (section 7.2). **The gate's refusals** (section 7.5). **Stored names:** `Operation::stored_names` gains `method.from`, `method.hinge`, `method.points.N`, and `method.edge`. **ARCHITECTURE.md**'s *Numbers in the file* gains the proportion (an invariant's wording, for the maintainer). **Timeline edits and suppression** (section 7.4). Each plane's rebuild is refused, naming it, until Planes 2, as M3.2's sketches waited for M3.3. **Protected:** `document-schema.json`, and the `add_feature` and `remove_feature` snapshots, and `tools.json` | **Round trip:** each method's example, a sketch on a plane, and a mirror about one, read and written back byte for byte. **The gate:** each refusal of section 7.5's first table, with its message. **Edits:** moving a plane after its sketch is refused as a cycle; removing a used plane is refused naming both; suppressing one suppresses its sketch, the sketch's pad, and a mirror about it |
| Planes 2: placed in the rebuild | Planes 1 | **The frame:** each method's n and d in the core (section 7.3), the rounds (section 7.4), a sketch on a plane placed by F1 and F2, and a mirror about a plane, its key line holding the plane's n and d. **`add_feature`** leaving out a sketch's `x` on a plane writes its `default_x`. **The `plane` read** (decision 7), and its MCP tool. **The rebuild's refusals** (section 7.5) | **Hand values:** every row of section 7.3's table and 7.8's, on the fake kernel and the real one. **Keys:** a plane's distance changed moves its sketch's step key and its mirror's, and a warm cache rebuilds them; an unrelated edit moves neither. **Determinism:** both platforms byte-identical, in the oracle's determinism sweep (`every_oracle_case_builds_the_same_every_time_and_everywhere`, crates/silico-oracle/tests/determinism.rs) |
| Planes 3: the oracle | Planes 2 | **`tests/oracle/planes.silico`,** protected, so the maintainer adds it, with its `oracle-reference.json` entries: every method, each with a pad sketched on it, `reversed` both ways, a plane on a plane, and a mirror about a plane. **The harness** builds each as section 7.8 says, checking that each sketch's offset lies in its datum's plane | **Every case** matches FreeCAD 1.1.3 in volume, area, centre of mass, box, counts, and validity, and every sketch's offset in FreeCAD is in-plane |
| Planes 4: the dialog and the canvas | Planes 2, M5.8, the prototype's Construction Geometry approved | **Fusion's *Construction Geometry* dialog,** *Type* Plane, its *Method* the four (decision 2), each row as fusion.md has it, with SolidWorks' behaviour: the references picked in the canvas by stable name (a face, an edge, three vertices) or in the browser (an origin plane, a plane), *Flip* as `reversed`, the distance and angle as manipulators. **Planes in the canvas:** drawn at the model's box padded 5% (SolidWorks), named, picked as sketch planes by `plane_pick` and as mirror planes, hidden and shown as origin planes are. **The browser** lists them under the origin's planes, in timeline order | **OK** writes exactly what the typed `add_feature` would. **An unstable name** is refused, saying why. **Cancel** restores the text byte for byte. **A sketch** started on a plane picked in the canvas sits on its frame |

## Decisions

Open, each with a recommendation.

1. **A type of its own.** **Recommended:** `plane`, a feature with no solid, referenced by its ID. *Alternatives:* (b) the roadmap's open decision 9(b), an `offset` on a sketch's plane: a field on every sketch for loft's sake, and nothing a mirror or a draft can share; (c) `construction_plane` as the word: longer, and a mirror's `"plane": "w0000001"` already reads as a plane. A plane's frame follows A4's F1 and F2, as open decision 9 asked.
2. **Which methods, and how they're written.** **Recommended:** four, one `method` each, as Fusion's dialog has them: `offset`, `angle`, `three_points`, and `normal_to_edge`, the ones the brief and loft need, each a direct port of FreeCAD's mode (or, for `angle`, of FreeCAD's pre-2015 datum and SolidWorks' At angle). *Alternatives:* (b) SolidWorks' references with constraints, the plane solved from them: a solver for planes, and "Fully defined" to explain; (c) FreeCAD's mode, references, and a free `AttachmentOffset`: an offset in six degrees of freedom whose meaning changes with the mode (P1r, and `b5b00f7aff`'s migration); (d) a guess from the references, as SolidWorks' "most likely plane" and FreeCAD's best fit: the dialog can guess, the file says which.
3. **The frame is F1 and F2's, the method's own origin dropped.** **Recommended:** a plane is n and d; a sketch on it stores its x token and `reversed`, as on a face (section 7.3). FreeCAD's origins (the centroid, the point on the edge, the vertex, the offset origin) and its Y-vertical x aren't kept, so `576294d30f`'s and `b5b00f7aff`'s breaks can't happen. *Alternatives:* (b) the plane stores a full frame, as FreeCAD's placement, and a sketch on it takes it whole: matches FreeCAD's sketches on datums, and gives a plane two kinds of frame where a face has one.
4. **`reversed` flips the normal only.** **Recommended:** the offset runs along `from`'s normal whatever the plane's `reversed`, so flipping a plane never moves it (SolidWorks' *Flip Normal*, "Flips the normal vector of the plane"; Fusion has no flip). A negative `distance` goes the other side. FreeCAD's `MapReversed` moves an offset plane to the other side (P1r), which the oracle's harness accounts for. *Alternatives:* (b) FreeCAD's order: a flip that moves a plane, two edits for one intention; (c) `distance` above 0 with a second flag for its side, as a pad's extent: two flags where a sign does.
5. **`normal_to_edge`: the proportion of the length, the normal along the edge, lines and circles first.** **Recommended:** `at` is a proportion of the edge's length from its start (Fusion's Proportional, "of the path length"), equal to FreeCAD's parameter fraction on a line or a circle (P6 shows them apart on a B-spline); the normal points along the edge, from its start to its end, as a pattern's edge direction does, where FreeCAD's points back (−C′, P5); and only straight and circular edges, until the kernel can measure along any curve. *Alternatives:* (b) FreeCAD's parameter fraction on any curve: a point that moves when OCCT reparametrizes the curve; (c) a length from the start (Fusion's Absolute) as well: added later as a second form of `at`.
6. **A proportion: a new kind of number.** **Recommended:** a plain number with at most nine decimals, read exactly as lengths and angles are (the document's format decisions: plain numbers, exponents exact), for `at` here and the helix's `turns` (docs/ports/helix.md, decision 4). *Alternatives:* (b) a length along the edge instead, and no new kind: no proportion survives a resize, which is Fusion's reason for Proportional; (c) any f64: two writers' 0.1 could differ in the last bit.
7. **The `plane` read.** **Recommended:** a published read giving each plane's n and d and its drawing frame, or its refusal, from the model (section 7.4): the app needs it to draw a plane, and an agent to check one, and `sketch` gives a frame only to a sketch. *Alternatives:* (b) a plane's frame in `timeline`'s entries: a read every client polls, made bigger for one kind of feature; (c) in `meshes`: the app's only.
8. **The mirror takes a plane.** **Recommended:** yes, in Planes 1, since it's one more reference kind in `MirrorPlane` and the mirror's key line (section 7.4); FreeCAD's `Mirrored` takes a datum (section 2), and the plan's open decision 9 named it. *Alternative:* a mirror's plane stays an origin plane or a face until a later step.
9. **Collinear points by distance.** **Recommended:** three points are refused when the triangle's least height is at most 1e-7 mm, the model's length tolerance, so the rule means the same on a 1 mm part and a 1 m one. FreeCAD's test is a sine, \|v̂₀₁ × v̂₀₂\| < 1e-7, which refuses points 0.1 mm off a line a kilometre long, and takes points 1e-8 mm apart if they're 1e-7 mm long. *Alternative:* FreeCAD's sine.

## Protected files the implementation touches

For the maintainer's approval, by addition; nothing else protected changes.

- `crates/silico-core/tests/contract/document-schema.json`: the `plane` type; the sketch plane's `{"feature", "x", "reversed"}` form; `MirrorPlaneSchema` taking a plane's ID; the proportion.
- `crates/silico-core/tests/contract/commands/add_feature.json` and `remove_feature.json`, the snapshots of the document's types: the `plane` type and the sketch's and mirror's new forms.
- `crates/silico-core/tests/contract/commands/plane.json`, new, with its examples, for the `plane` read; `crates/silico-mcp/tests/contract/tools.json`: the `plane` tool, and `add_feature`'s and `remove_feature`'s schemas as the core's snapshots build them.
- `tests/oracle/planes.silico`, new, and `tests/determinism/oracle-reference.json`'s entries for it.
- Not changed: the naming scheme, `naming-scheme-*.silico`, `warning-codes.txt`, `tests/golden/`, and the stress references (no kernel request).
