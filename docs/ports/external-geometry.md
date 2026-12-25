# Holding a sketch to the model

A sketch's relations and dimensions to the model's own edges and vertices, and a model's edges turned into sketch curves: SolidWorks' relations to model geometry and *Convert Entities*, Fusion's *Project*, FreeCAD's *external geometry*. Today a Silico sketch can name only its own members, its two axes, and its origin, so nobody can dimension from an edge of the part, put a line along one, or start a line at a corner. docs/ports/sketcher.md left this out of M3 because it needed stable names, which exist since M2.7.

It also closes a rounding. A dimension is held to six decimals, so one typed to a rim whose radius isn't a round number misses the rim by up to 0.0000005 mm. A corner that near a turned part's rim, but not on it, is where a study of OCCT's booleans (in progress, not in the repository) found results that are wrong and called valid. A sketch that holds the edge itself has no number to round (section 7.6).

**Nothing here is built.** Sections 1 to 4 say what FreeCAD, SolidWorks, and Fusion do. Sections 5 to 9 design Silico's: the document, the solve, the rebuild, the refusals, and the exactness. *Proposed steps* is an outline for the roadmap, whose place in the order is the maintainer's to decide. It changes the document's format, and *Decisions* records what was ruled, by whom, and what's still his.

## Sources

- **FreeCAD 1.1.3** (tag `1.1.3`, `145529fe74`), read from the maintainer's clone. **SO** is `src/Mod/Sketcher/App/SketchObject.cpp`, and a line number is 1.1.3's.
- **FreeCAD's main** at the clone's head, for later fixes. A commit is "in 1.1.3" when it's an ancestor of the tag, or a named backport.
- **FreeCAD 1.1.3, run** headless on a GitHub runner (section 1.8). What was seen there is marked *(run)*. Everything else said of FreeCAD was read, not run.
- **SolidWorks' help, 2027,** and **Fusion's help,** both read on 2026-12-25, each page linked where it's used. Autodesk's support articles on lost projections refused the download, so nothing here rests on them.
- **Silico's own code and notes** on main at `3b697ccd`: docs/ports/attacher.md (a sketch on a face, placed in rounds), docs/ports/references.md, docs/design/m3.2-sketch-format.md (D2, D4, D6, and the gate), m3.3-solving.md, m3.4-stored-coordinates.md, docs/ports/construction-planes.md.

## 1. What FreeCAD 1.1.3 does

### 1.1 What it stores

A sketch holds both the links and what they gave:

- `ExternalGeometry`, the links: an object and an element each (SO:138–142).
- `ExternalTypes`: 0 a projection, 1 an intersection with the sketch's plane, 2 both (SO:143–147).
- `ExternalGeo`, hidden: the projected curves and points themselves, the two axes first (SO:158–162). Each carries its link's name and flags: *Defining*, *Frozen*, *Detached*, *Missing*, *Sync* (`ExternalGeometryExtension.h`).
- `_ExternalGeoVersion`, 1 for a new sketch: which projection rules made them (SO:173–177, 228).

A constraint names one by its index, −3 and below, −1 and −2 being the axes.

### 1.2 What may be linked

`isExternalAllowed` (SO:4207–4265) refuses another document's object, one that depends on the sketch, and one of another part ("should be done via shapebinders only"); and, for a sketch in a body, one of another body or of none. It doesn't ask about order: a sketch may name a feature later in the tree that doesn't depend on it. The tool's own check for that is commented out, "TODO may be this should be in SketchObject::isExternalAllowed() (2015-08-07)" (`src/Mod/Sketcher/Gui/DrawSketchHandlerExternal.h:99`).

`addExternal` (SO:7476–7609) refuses the same element twice, and turns a projection asked for as an intersection too into *both*. A projection that throws is logged and skipped (section 1.6), so the link stays with nothing drawn for it. `delExternal` (SO:7612–) deletes everything the same link gave, and the constraints on it.

### 1.3 What each element becomes

| Element | Projected | Where |
|---|---|---|
| A vertex | A point | SO:9249, 9360 |
| A straight edge | A segment between its projected ends; under 1e-7 mm long, a point at their middle; an infinite one is cut at ±10,000 | SO:8060–8100 |
| A circle or arc, its axis along the sketch's normal (to 1e-7) | A circle, or an arc | SO:8486–8513 |
| The same, its axis square to the normal | A segment: the diameter, or as much of it as the arc covers | SO:8518–8622 |
| The same, tilted | An ellipse, or an arc of one | SO:8623–8682 |
| An ellipse | An ellipse; a circle when its two seen radii are equal | SO:8685– |
| Another curve, flat, its plane square to the sketch's | A segment, from its bounding box (version 1 on) | SO:8815– |
| Another curve | What `BRepOffsetAPI_NormalProjection` gives: a B-spline or a conic; other kinds throw "Not yet supported geometry for external geometry" | SO:8917, 8314–8456 |
| A flat face | Each of its edges; seen edge-on, one segment from the least to the greatest | SO:9011–9100 |
| A curved face | Its outline as seen, by hidden-line removal | SO:8939, 9102–9112 |
| Any face, by intersection | Where the sketch's plane cuts it (`FCBRepAlgoAPI_Section`), its pieces refitted as one arc where they make one (`ArcFitTolerance`) | SO:9378–9411 |

An arc is told from a whole circle by its ends: a squared distance under 1e-7, so ends within 0.00032 mm of each other read as a whole circle (SO:8496, 8663). Main tests the parameters instead (`d0c7ab7d62`).

### 1.4 In the solver

Externals go in as fixed values, after the sketch's own (`Sketch.cpp:250–255`), with no arc rules (`Sketch.cpp:939–942`). A dimension that names nothing but externals can't be *made* driving (SO:953–958), but one added as driving stays so, and the sketch no longer solves *(run)*.

### 1.5 Defining or reference

An external is a reference, drawn and constrained to, or *defining*: then it's part of the sketch's shape and its profile, named `ExternalEdge<n>` (SO:382–400). A flag set on one curve goes to everything its link gave (SO:2187–2248).

### 1.6 When it's worked out

`SketchObject::execute` places the sketch, projects every link again, solves, and makes the shape, in that order (SO:262–290). `rebuildExternalGeometry` (SO:9117–9547) looks up a missing link again by its mapped name first, so one that comes back heals (SO:9149–9170); skips a frozen one (SO:9225–9240); logs and skips one whose projection throws (SO:9420–9437); and keeps each curve's number and flags (SO:9453–9500).

### 1.7 When the element goes

This is the part not to port.

- The curve **stays where it was last seen**, flagged *Missing*, and its link is **erased** from `ExternalGeometry` (SO:9503–9539).
- "Missing external geometry reference" is thrown (SO:9545), and `execute` **swallows it**: "missing reference geometry is not considered an error while we sort out sketcher UI" (SO:279–286, `27ca64a201`). A line goes to the log.
- The sketch then **solves against the old place** and reads as valid.

`fixExternalGeometry` (SO:9549–9600), run by hand, re-points each missing link to the first element its history relates to. Main reports broken externals in the tree (`07b2d9973d`).

### 1.8 Run

Hosted runs of 1.1.3 on 2026-12-25 (51754792029, 51759694898, and 51765599561), from a branch that's since gone.

**An edge that moves.** A block 40 wide, and a sketch on its top held to its right edge. The width is then edited once:

| Width | 100 | 80 | 60 | 50 | 42 | 36 | 34 | 30 | 20 |
|---|---|---|---|---|---|---|---|---|---|
| A circle's centre 5 inside the edge ends at | 95 | 75 | 55 | 45 | 37 | 31 | **39** | **35** | **25** |
| It should | 95 | 75 | 55 | 45 | 37 | 31 | 29 | 25 | 15 |

A circle tangent to the edge does the same, and so does the side of a rectangle 5 inside it. Every narrowing by more than the 5 puts the sketch on the other side of the edge, and FreeCAD calls each one valid. Taken down a millimetre at a time, 20 gives 15.

**A corner that moves.** The same block, and a sketch held to its top corner at (40, 0, 10): a point 5 from it, one a `DistanceX` of 5 from it, one 5 from it on the edge, and a tab starting on it. **None of them moved, at any width.** The tab stays at 40 to 50 while the block goes to 100 or 20, and the sketch is up to date and valid. It's section 1.7 with nothing deleted: the first edit of the width gives the pad's corners new mapped names (`#19:2;:U;XTR…` becomes `#21:1;:U2;XTR…`), so the link is lost and the old place kept. The bottom corners do the same, and an edge held beside one keeps its link. From 50 to 60 the new names stay; whether a corner picked after that first edit follows wasn't tried. A corner of a plain `Part::Box` follows. Silico names a pad's corner by its sketch point's ID, which a dimension doesn't change.

**An edge that goes.** A circle's centre on a round pocket's rim, the pocket then made square: the link is gone from `ExternalGeometry`, the circle is still at the old centre, both constraints are still there, and the sketch is valid (section 1.7).

**What an element becomes:**

- A line seen end-on is a point, and so is one seen 5e-8 long; seen 2e-7 long, it's a segment.
- A circle seen edge-on is a segment, and one tilted 30° an ellipse.
- An arc of radius 10 whose ends are 0.0003 mm apart is **the whole circle**, whether it's that short or that near a whole turn. At 0.0004 mm it's an arc.
- A cylinder's side face is its two circles.

**What may be named.** A sketch is refused its own pad's edge. A sketch before a pocket is given that pocket's rim.

**To the last bit?** A point coincident with a vertex, on a face turned or tilted in space, is within 3e-17 of its external, and back in the model within 1.5e-14 mm of the vertex, on a part 30 mm across. Some are exact and some aren't.

## 2. FreeCAD's history

What each fix says about the port. All are in 1.1.3 unless marked.

| Commit | What and why | What Silico takes |
|---|---|---|
| `137904c5a8`, `6b89ba2641`, `d83e488394` (2011-12) | External geometry begins: segments, fixed | |
| `c6de527391` (2011-12), `adfcd154c6` (2017-12) | A fixed arc's own rules, and a B-spline's, over-constrain a sketch | An arc on three references is sent fixed, with no arc rules (section 5.4) |
| `0ab5a83903` (2011-12), `e5953cedac` (2012-07) | Circles and arcs, then points | |
| `97fb44ddd5` (2013-07) | A circle whose projection became a B-spline | The core projects the circle it's told of; nothing is recognised afterwards |
| `2c37723217`, `be9365679f`, `02ce7395aa` (2013-09), `0f75ad6637` (2016-05), `0ac32464e4` (2018-03) | Which objects may be linked: other bodies, other parts, one check for all | Any solid live at the sketch's place, whatever body (section 5.2) |
| `e91e3b241f` (2014-01), `0767cd35f8` (2015-01), `77eedb84f8` (2024-06) | Arcs that came out flipped, reversed, or with an end that jumped as the angle passed 90° | A circular edge is its whole circle, so there's no half to choose |
| `e7b44d2866` (2014-03), `07f3f8257b` (2014-05), `dc224265fa` (2015-10) | A new support crashed; then dropped the externals; then made constraints vanish | A new plane changes no reference; each is projected again, or refused by name |
| `fc903d93df` (2014-11), `a067a7c25a` (2014-10), `0b081876e5` (2014-12), `95fcaccfd8` (2021-02) | Tilted circles as ellipses, and ellipses turned the wrong way | Neither: no ellipses in a sketch (decision Q7) |
| `aeabffeed8` (2015-01), `01ba165d9a` (2015-09), `d8109df4c7` (2012-01) | Deleting externals, and the constraints left behind | `sketch_remove` takes a reference's constraints with it, as a member's |
| `81015b3f44` (2015-10) | Infinite lines | None in a solid |
| `632eaeadeb` (2015-12) | A crash in the diagnosis of a sketch with nothing to solve: only externals, and a distance between two | A rectangle converted from a face, every corner a reference, is that sketch, and a test (section 11) |
| `2d22e7a21a` (2024-06), `3321b13218` (2025-07) | Crashes on a link that wasn't there, and an index past the end | IDs, not indexes |
| `2ecfb6743b` (2017-02), `0aed23ca81` (2025-02) | B-splines | Refused by name |
| `80e4b36f37` (2018-09), `bc2d3e9d2b` (2020-10) | The tools' checks for fixed geometry: *Equal* on an axis, and which externals count as fixed | One rule at the gate, not one a tool: a constraint must name something the solve can move (section 5.5) |
| `a56a22de56` (2021-01), `1de0e96467` (2023-06) | A horizontal distance on an external edge, and a circle's distance to an external circle, that failed: a wrong case, and an index unchecked | References and members are found by ID, by one function |
| `42bf92ad12` (2024-07), `4aaf72dcc2` (2024-07) | Topological naming: the links by mapped name, the projections kept, the flags | Stable names (section 5.2) |
| `27ca64a201` (2024-09) | A missing external is no longer an error | **Not taken.** It's `reference_broken` (section 7.3) |
| `1c514f5a15` (2024-10), `c5387aba66` (2025-11) | Whole faces | Conversion takes a face's edges (section 5.6) |
| `f3c79302c4` (2024-11), `6ddb0165ff` (2025-12, in 1.1.3 as `3dc4f11b2b`) | *Defining* externals, and new ones that were always construction | Not taken: a converted edge is an ordinary curve (decision Q4) |
| `0e5e071d72` (2024-11), `ac788df608` (2024-11) | Intersections; "External" renamed *Projection* | Later: it needs the kernel (section 8) |
| `ac68914244` (2026-01) | Coordinate systems' axes and planes | Later: a construction plane seen edge-on |
| `b3894fb5dc` (2026-03) | Old files keep the old projection rules, by a version | One rule, and drift says when a result moves |
| `d0c7ab7d62` (2026-01), **main** | Bézier and offset curves; a short arc no longer read as a circle | A circle and its arcs are one kind |
| `83d14b785e`, `cc802c341d`, `13bd837630` (2026), **main** | Crashes on deleting and rebuilding; the construction flag read backwards for externals | |
| `e1e72c9195` (2026-08), **main** | Constraints gain a stored side, and an external's direction decides it when an old file is read | A line's direction is stored (section 5.3) |
| `999fed9c4e` (2026-08), **main** | A dimension picks a model edge or vertex directly, with no *Projection* first | The same, as SolidWorks has it (section 9) |
| `07b2d9973d` (2026-09), **main** | A broken external is marked in the tree | Refused, not marked |

## 3. FreeCAD's tests

At 1.1.3. "Port" means a Silico test from the same setup, its expected values by hand.

| Test | What it does | Port |
|---|---|---|
| `TestSketcherSolver.py` `testRemovedExternalGeometryReference` (511–562) | A sketch names a hole's `Edge29`, an edge of its modelled thread; the thread goes, the hole has 17 edges, and `ExternalGeometry` is empty | The setup, not the result: the reference is `reference_broken`, stays in the file as written, and heals when the edge comes back. Silico has no modelled threads, so the edge that goes is a counterbore's rim |
| `testSaveLoadWithExternalGeometryReference` (564–608) | A 30 × 30 pad, its `Edge12` named; the pad's sketch edited, saved, loaded, and **edited again**; the link is still `Edge12`, not marked missing | The same three edits, the reference still found, and the file's text the same after a save and a load |
| `testTNPExternalGeometryStored` (610–670) | Three externals stored, two of them the axes with an empty link | Not ported: Silico has no axes in the list |
| `TestSketchValidateCoincidents.py` `testDeleteConstraintsToExternalCase` (from 87) | A box's edge named, a line equal to it; deleting the constraints to externals leaves 1 of 2 | Removing a reference removes the constraints that name it, and no other |
| `testExternalGeoDeletion` (from 131) | An external on another sketch's edge, the edge deleted there: the link goes, and the curve and both constraints on it stay | Not ported: that's section 1.7's ghost. The reference is `reference_broken` |
| `SketchObject.cpp` (tests) `testGeoIdFromShapeTypeExternalEdge` (64) | `ExternalEdge<n>` as an index | Not ported: IDs |
| `TestTopologicalNamingProblem.py` `testPD_TNPSketchPadSketchExternal` (2383–2385) | `pass`, a TODO | **Written, not ported:** it's the case that matters. A sketch holds to a pad's edge, an earlier feature is edited so the edge's number changes, and the sketch still holds to that edge |
| Main: `TestSketcherEllipse.py` `testProjectEllipse1`–`7` | Ellipses projected | Not ported (decision Q7) |
| Main: `testReversedExternalGeometryLeavesSketchInPlace`, `testLegacyExternalGeometryOrientationMigration` | An external edge whose direction turns round doesn't move the sketch | Port the first: an edge the kernel gives the other way round changes nothing (section 5.3) |
| Main: `SketchObjectChanges.cpp` `testAddExternalIncreasesCount`, `testDelExternal*` (18–93) | Counts after an add and a delete | Covered by the commands' own tests |

## 4. SolidWorks and Fusion

### 4.1 SolidWorks

- **A relation takes model geometry directly.** "When you create relations, at least one of the items must be a sketch entity. Other items can be either a sketch entity or an edge, face, vertex, origin, plane, axis, or curve from another sketch that forms a line or arc when projected on the sketch plane" ([Geometric Relations](https://help.solidworks.com/2027/english/SolidWorks/sldworks/c_Geometric_Relations.htm)).
- **What the relation is to** ([Description of Sketch Relations](https://help.solidworks.com/2027/english/SolidWorks/sldworks/c_Description_of_Sketch_Relations.htm)):
  - "When you create a relation to a line, the relation is to the infinite line, not just the sketched line segment, or the physical edge."
  - "When you create a relation to an arc segment or elliptical segment, the relation is actually to the full circle or ellipse."
  - "If you create a relation to an item that does not lie on the sketch plane, the resulting relation applies to the projection of that item as it appears on the sketch plane."
- **Smart Dimension does too:** the angle between "two lines, or a line and a model edge"; "two parallel lines or a line and a parallel model edge"; "the point and the line or model edge"; "One of the points can be a model vertex"; and a linear edge's midpoint, by *Select Midpoint* ([Dimensioning a 2D Sketch](https://help.solidworks.com/2027/english/SolidWorks/sldworks/t_Dimensioning_a_2D_Sketch.htm)).
- **Convert Entities** takes "a model edge, loop, face, curve, external sketch contour, set of edges, or set of curves", and leaves two relations ([Using Convert Entities](https://help.solidworks.com/2027/english/SolidWorks/sldworks/t_Using_Convert_Entities.htm)):
  - *On Edge*, "Created between the new sketch curve and the entity, which causes the curve to update if the entity changes";
  - *Fixed*, "Created internally on the endpoints of the sketch entity so the sketch remains fully defined", not shown, and gone when an end is dragged.
- **Intersection Curve** makes a sketch curve where "a plane and a surface or a model face" meet ([Intersection Curves](https://help.solidworks.com/2027/english/SolidWorks/sldworks/c_Intersection_Curves.htm)).
- **When the edge goes, it dangles.** "Relations or dimensions dangle when the entity (external to the sketch) to which the relation or dimension is applied either changes or is deleted" ([FAQ Sketch Relations](https://help.solidworks.com/2027/english/SolidWorks/sldworks/c_FAQ_Sketch_Relations.htm)). Dangling items are drawn olive. They're repaired by dragging the dangling handle to another entity, by *Replace*, or by a search for a replacement ([Dangling Geometry](https://help.solidworks.com/2027/english/SolidWorks/sldworks/HIDE_SKETCH_EXTREFS_FAIL.htm)). What's Wrong counts them among its errors, and geometry isn't built when there are errors (docs/ux/solidworks.md, §5).
- **Nothing later.** The help has no sentence on a sketch naming a later feature. "You cannot reorder a child feature before its parent" ([Parent and Child Relations](https://help.solidworks.com/2027/english/SolidWorks/sldworks/c_Parent_and_Child_Relations.htm)) makes it impossible, and the rollback bar's rolled-back features are "gray and unavailable" ([Rollback Bar](https://help.solidworks.com/2027/english/SolidWorks/sldworks/c_rollback_bar.htm)).
- **The help doesn't say** which way an edge points for a dimension's side, or which of two places a sketch takes when an edge moves past it.

### 4.2 Fusion

- **Project first, then constrain.** *Project* makes "copies of existing model geometry", "locked by default", drawn purple ([Project geometry](https://help.autodesk.com/cloudhelp/ENU/Fusion-Sketch/files/GUID-850061C4-71F5-4418-AF9C-F0D232022F9C.htm), [Project reference](https://help.autodesk.com/cloudhelp/ENU/Fusion-Sketch/files/GUID-6EE7B230-A280-45B7-8868-D96E4CE44B62.htm)). *Projection Link*, on by default, keeps them with the model.
- **A sketch on a face starts with its edges:** "If you create a sketch on an existing planar face, the edges of that face automatically project into the sketch" (Project reference).
- **A lost link** is "a yellow warning … on the Sketch feature in the Timeline", the geometry orange or yellow in the canvas. *Manage Lost Projections*, from the timeline's right click, offers *Re-Link*, *Break Link*, and *Delete Geometry* for each (Project geometry).
- **The Sketch Palette** has *Show Projected Geometries*.
- **Intersect** projects what the sketch's plane cuts ([Project and include geometry](https://help.autodesk.com/cloudhelp/ENU/Fusion-Sketch/files/SKT-SKETCH-CREATE-PROJECT-INCLUDE.htm)).

### 4.3 What each leaves out

Neither help says what a relation to a cylinder's hidden seam does, how many references a sketch may have, or what a projection that isn't a line or an arc does to a relation, beyond SolidWorks' "forms a line or arc when projected".

## 5. The document

### 5.1 A sketch lists what it holds to

A sketch gains `references`, written after `plane` and before `points`, sorted by ID, and left out when it's empty, as `parameters` is. So no file written before it changes by a byte. The example is a block 40 × 30 × 10 with a Ø6 hole 5 mm in from its right side, and a tab drawn from its corner:

```json
"plane": {"face": "p0000001.pad.Face(G s0000001.sketch.Face1)", "x": "+x", "reversed": false},
"references": [
  {"id": "ra000001", "type": "line", "element": "p0000001.pad.Edge(G s0000001.sketch.Edge.na000002)", "along": "y_axis", "x1": 40, "y1": 0, "x2": 40, "y2": 30},
  {"id": "ra000002", "type": "point", "element": "p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000002)", "x": 40, "y": 0}
],
```

- **`id`** is one of the sketch's own IDs. A constraint, or a curve's end, names it as it names a point or a line.
- **`type`** says what the element is taken as, and which fields follow:

| `type` | Is | Its element | Its last place |
|---|---|---|---|
| `point` | A place | A vertex | `x`, `y` |
| `center` | A place: the centre | A circular edge, whole or an arc | `x`, `y` |
| `line` | An infinite line with a direction, as an axis is. It has no ends and no length | A straight edge | `x1`, `y1`, `x2`, `y2`: the edge's two ends as seen, in `along`'s order |
| `circle` | A whole circle, run counter-clockwise in the sketch whatever the edge's own way | A circular edge, whole or an arc | `x`, `y`, `radius` |

- **`element`** is the stable name of an edge or a vertex, as a fillet's `edges` holds one.
- **`along`** says which way a line points (section 5.3).
- **The rest is where the element was last seen,** as a save found it, in the sketch's millimetres, written in full as a point's `x` and `y` are. It's where the solve starts from, never a result: section 6.2 says why the file needs it. The gate, which has no model, also measures by it a curve that ends on a reference (section 7.3). It's compared with the model at every rebuild, reported as drift when it differs, and rewritten by a save. All of it may be left out of a `sketch_add`, which fills it in.

**What's referenced is the element as seen along the sketch's normal,** its projection onto the sketch's plane: SolidWorks' rule and FreeCAD's. So a distance to a reference is measured in the sketch's plane, not in space.

An infinite line and a whole circle are SolidWorks' reading too: "the relation is to the infinite line, not just … the physical edge", and "to the full circle". FreeCAD's segments and arcs have ends, and its fixes for short, flipped, and jumping arcs (section 2) are all about them.

### 5.2 Which elements

A vertex, a straight edge, or a circular edge, of **any solid live at the sketch's place** in the timeline: made by a feature before the sketch, and consumed by none before it. That's the rule a sketch's face has already (docs/ports/attacher.md, *Where the face is looked for*). It needn't be the solid the sketch sits on, nor touch the sketch's plane. FreeCAD refuses another body's; Silico has no reason to.

- **An earlier sketch's curves** aren't taken yet (section 8). A pad's edges already reach its profile's curves through the model.
- **A later feature's elements** can't be named at all, and neither can those of a feature built from this sketch. The gate refuses a name whose maker isn't before the sketch, as it does for a face sketch. FreeCAD allows a later feature that doesn't depend on the sketch (section 1.2), SolidWorks makes one impossible (section 4.1).

### 5.3 Which way a line points

A side (`left`, `right`), a signed angle, and a `tangent_on`'s direction are all read along a line, so a referenced line needs a direction. The kernel's own order of an edge's ends can't give it: an edit can turn it round with nothing said (a pad's `reversed` turns the edges along its side).

So the file says it: `along` is `x_axis` or `y_axis`, the sketch's own axes, and the line points the way that has a positive component along that axis. A reference along `x_axis` on the edge at y = 0 reads exactly as the constraint word `x_axis` does. `sketch_add` may leave it out and gets the axis nearer the line, `x_axis` where they tie, as a face sketch's `plane.x` is filled in.

**The line is the one through its edge's two ends as the sketch sees them,** put in `along`'s order. Nothing else is worked out, so a corner on the edge's vertex is on the line to the last bit, and the kernel giving the edge the other way round changes no bit. The two ends are where the line was last seen. No constraint can name one: the line is infinite to all of them.

**A line square to its `along`,** to 1e-7 radians, is refused (`reference_broken`, the other axis as its candidate), whether or not a constraint reads its direction: the file's own words can't be met.

**What's left.** A line that an edit turns past the square in one step then points the other way. A side against it is refused, since the solve is checked against it (section 6.4). An `angle` or a `tangent_on` against it can solve half a turn round and say nothing. Section 11 has it as a test, so that it's known, and docs/mcp.md should say it.

### 5.4 Curves on a reference

**A curve may name a `point` or a `center` as its end or its centre,** where today it names one of the sketch's points. That is how a corner is put on a vertex, and it's exact (section 7.6): the corner isn't held near the vertex, it is the vertex as the sketch sees it. FreeCAD adds a coincidence instead, which its solver holds to 1e-10.

It widens decision D2 of M3.2 (curves share points), which let a curve name only the sketch's own. A curve still can't name `origin`: a profile's corner is named by its point's ID, a reference has one, and `origin` hasn't.

- **A point no curve uses** (a hole's) is put on a vertex by a `horizontal_points` and a `vertical_points`, as one is put on the origin today. A reference is not one of the sketch's points, so a hole feature never drills at one.
- **An arc on three references** has nothing left to solve. It's sent as fixed values, with no arc rules, as `c6de527391` found it must be, and judged by the rule the kernel has: an end more than 1e-7 mm off the arc's circle is refused (`Curve::off_circle`), a construction arc's too.
- **Merging** a reference with a point keeps the reference and reports the point removed. Merging two references is refused: neither can move.

### 5.5 What a constraint may say of one

A `point` or a `center` fits where `origin` does, a `line` where an axis does, and a `circle` where a circle does. None has ends, so none fits where a form needs a curve's end.

| Form | With a reference |
|---|---|
| `horizontal_points`, `vertical_points`, `distance`, `distance_x`, `distance_y` | To a `point` or `center` |
| `point_line_distance` | From a point to a `line`, or from a `point` or `center` to one of the sketch's lines |
| `on` | A point on a `line` or a `circle`; a `point` or `center` on one of the sketch's curves |
| `parallel`, `perpendicular`, `angle` | To a `line` |
| `equal` | To a `circle`: equal radii. A `line` is refused, having no length, as an axis is |
| `midpoint` | A `point` or `center` at the middle of one of the sketch's lines. The middle of a `line` is refused |
| `symmetric` | Two points about a `line`, a `point`, or a `center`; or a point and a `point` about a line |
| `tangent` | To a `line` (`left`, `right`) or a `circle` (`outside`, `inside`) |
| `tangent_at` | At a `point` or `center` that both curves end on |
| `tangent_on` | A curve's own end on a `line` or a `circle`, along or against its direction |
| `horizontal`, `vertical`, `length`, `radius`, `diameter` | Refused: they'd be about the model alone |

SolidWorks' *Midpoint* and *Equal* on an edge are still written exactly: `symmetric` of the edge's two vertices about the point, and `equal` to a construction line drawn between them.

**The gate's rule,** which widens one it has: **a constraint must name something the solve can move.** That's one of the sketch's points, a line or an arc with at least one point of its own, or any circle, whose radius is its own. It covers FreeCAD's checks for constraints between fixed things (section 2), a driven dimension between two edges (Measure's job), and a `tangent_on` whose point and whose curve are both fixed, since the half that puts the point on the curve would move nothing.

The gate's rules about a curve's own ends (an `on` of a line's end on that line, say) read a reference the curve names as that end.

**The same element, by its name as written, in two references of one `type`** is refused, as an edge written twice in a fillet is. Two names that find one place are two IDs at one place, which the profile refuses already, naming both.

### 5.6 Converting edges

SolidWorks' *Convert Entities* and Fusion's *Project* turn model edges into sketch curves. In Silico they become **ordinary curves on references**, so a converted edge can be trimmed, made construction, dimensioned to, and named, like any other:

| Edge | Becomes |
|---|---|
| Straight | Its two vertices as `point` references, and a line on them |
| An arc | Its two vertices and its `center`, and an arc on the three |
| A whole circle | Its `center` and its `circle`, a circle on the centre, and an `equal` that holds its radius |
| A planar face | Each of its edges, by the rows above, corners shared |
| Anything else, or an edge that isn't a line or a circle as seen | Refused, naming it |

The whole selection is taken or refused, as one edit. The core works it out, not the client, so an agent and the app get the same members. A face is a way of picking its edges: the sketch doesn't remember it, and an edge the face gains later isn't added.

**Two ways it isn't SolidWorks' *On Edge*.** It holds to the edge's vertices, not to the edge:

- When an edit upstream chamfers a corner away, the vertex is gone and the reference is broken. SolidWorks' relation is to the edge, and "causes the curve to update if the entity changes". An `end` type, an edge's end whatever vertex it has, could be added later.
- A converted arc is the counter-clockwise arc on its three points. If the edge becomes the other arc between the same vertices, the sketch keeps the first.

## 6. The solve

### 6.1 As fixed values

The sketch worker's message already holds what this needs: a system is values, some of them unknown, and geometry made of them (`SketchSystem`). `origin` and the axes are geometry on values that aren't unknown, and a reference is one more: a point, a line through its two points, or a circle. **No change to the protocol, the worker, or PlaneGCS.**

A reference adds no degree of freedom, no row, and no unknown. FreeCAD sends externals the same way (section 1.4).

### 6.2 When the edge has moved

`origin` and the axes never move. A referenced edge does, whenever something upstream is edited, and that's new. A solve starts from the coordinates the file holds (M3.4), and FreeCAD's distance and tangent rows have no sign: `PointLineDistance` and `Distance` are met on either side. So where the solve starts decides which side it ends on.

The block narrowed or widened from 40 in one edit, as worked by hand from the rows:

| | Edited to | From the stored sketch alone | Meant |
|---|---|---|---|
| A hole 5 to the left of the edge, stored at x = 35 | 34 | 39, on the wrong side: refused | 29 |
| | 30 | 35, already 5 away, on the wrong side: refused | 25 |
| A tab from the shared corner, 10 long, its end stored at x = 50 | 60 | 50, already 10 away: **the tab points into the part, and nothing says so** | 70 |
| A point 5 from a corner, `on` an edge through it, stored at x = 45 | 50 | 45, already 5 away: **the same** | 55 |
| A circle tangent to the edge | as the hole | as the hole | as the hole |

Any narrowing by more than the dimension is refused, and any row met by chance is wrong without a word. The second can't even be seen as drift, since the sketch's numbers don't change. FreeCAD ends on the wrong side of an edge the same way, and calls it valid (section 1.8).

**So the file holds where each reference was last seen, and the sketch is carried from there.** If every reference is where the file has it, bit for bit, the sketch is solved once. If any has moved:

1. **Where they were.** Solve with the references fixed where the file has them. That's the file's own sketch, so it's usually no work; it's some when a constraint was edited too.
2. **A hair on.** Solve with them 1/1024 of the way to where they are now, starting from 1.
3. **To the end.** Draw the straight line through those two answers to the end of the move, and solve there, on the references as placed. This is the solve that counts.
4. **Accept a step only if it solved and nothing turned** since the last step accepted (the table below). If something did, halve the step and go again from the last answer accepted. After a step accepted, try one twice as long.
5. **Give up, and say so,** after 100 solves, at a step under 2⁻³⁰ of the way, or if the sketch doesn't solve in step 1, where its references were. The sketch is refused (section 7.3). It's never solved from the file's coordinates instead.

What a step may not turn:

| What the sketch holds | What's watched |
|---|---|
| A line; an arc's start and end about its centre | Its direction, to an eighth of a turn |
| Two points at a distance (`distance`, `length`); a point `on` a circle or an arc, about its centre; two rounds tangent, centre to centre | The direction from one to the other, to an eighth of a turn |
| A point at a distance from a line; a line's `tangent` | Its side |
| A point held by two of these: a distance from a place, a circle or an arc it's on | Its side of the line through the two centres |
| A point held by one of those and by a line: on it, at a distance from it, or level with, above, or a `distance_x` or `distance_y` from a place | Its side of the centre, along the line |

The last two rows are the points that have two places, where two circles or a line and a circle cross. The two can be close enough together that a switch between them turns nothing by an eighth. Where they're within 1e-7 mm of each other the side isn't read, since either is a fair way on.

**So the last place can be the reason a sketch is refused, and never the reason one is silently another shape.** There are two ways on from that refusal, and the error gives both: make the edit upstream in smaller ones with a save between, or clear the reference's last place (`set_field` with the reference given and its place left out), which fills it in from the model and says "solve it from where it's drawn". A file changed by hand has no session, so `silico fmt` needs a flag that does the second, as `--merge-touching` is one for joining ends.

Between the two places every point goes straight: a vertex, a centre, each end of a line's edge; and so does a radius. So what lies on an edge stays on it the whole way, whatever way the edge turns. A line's two ends are paired with the placed ones the way that turns it less: it's carried as a line, and only the solve that counts reads its direction, from `along`.

**Why the straight line.** Where the references move and don't turn, what hangs on them moves by the same amount, so step 3 starts at its answer whatever the distance. Each solve is an ordinary one on fixed values. Nothing in the protocol, the worker, or PlaneGCS changes.

**Why not something simpler.** Four were tried on the way here:

- *The references as unknowns,* starting where they were and held to where they are. PlaneGCS cuts its steps short (its trust region starts at 0.1), so the edge gets ahead of the hole, passes it, and the hole ends on the wrong side: at a width of 80 the tab points into the part *(run)*.
- *Equal steps shorter than the least dimension.* Right, and 200 solves for a move of 100 past a dimension of 0.5.
- *A line kept as a point and a direction.* While an edge turns, the line and a corner on it part company, and a hole held to both is refused, or ends wrong.
- *The last place kept in the session's memory.* The same file would build two parts.

**What was tried.** On the solver itself, FreeCAD 1.1.3's build of it *(run)*, each step a new sketch on fixed externals:

- A hole and a circle 5 inside an edge, a tab 10 out from its corner, and a hole and a tab at 0.5, the edge moved to 17 widths from 1 to 5,000, or turned by steps of 15° to 90 either way while it moved by up to 300 mm and got up to ten times shorter or longer: **265 of 265 right,** in at most 14 solves for a dimension of 5 or 10, and 64 for 0.5.
- A point where two circles cross, and one where a line and a circle do, moved, resized, and turned at random: under a quarter turn, 116 of 120 right and 4 refused; from there to half a turn, 77 of 120 right and 43 refused. **None wrong.**
- The sketch's plane reversed: a point held from two corners is refused, and one held off a line and a corner goes to its mirror's place.
- A sketch with no answer where its references last were is refused, though a plain solve finds one where they are.

In a copy of PlaneGCS's DogLeg, in Python:

- The table's cases, and a point on a rim held level: right at every whole width from 1 to 600, and at 1,000, 5,000, and 50,000, in at most 5 solves.
- A hole and a tab on an edge that moves, turns by each degree to 90 either way, and gets up to ten times shorter or longer, at dimensions of 5, 0.5, and 0.05: 9,290 of 9,774 right, none wrong. The 484 refused all have the 0.05.
- A point where two circles cross, and one where a line and a circle do, moved at random by hundreds of millimetres, resized, and turned by up to half a turn, all at once: 7,500 tried, 5,618 right, 1,882 refused, none wrong. Without the table's last two rows, 901 of them ended wrong.

**What it can't promise.**

- *An edge turned by more than a quarter turn in one edit* is the same line both ways round, so it's carried the shorter way. A side against it is then read by `along`, and refused if it's wrong; a tab off its corner ends on the side it was on in space, and nothing says so.
- *References turned together by about half a turn* go through one another on the way, and are mostly refused.
- *A place that three rows or more decide together* isn't watched, only what each row or pair of rows says of it.
- *Two answers that meet on the way:* either may follow.
- It gives the sketch that dragging the edge there would give, which isn't always the one a person has in mind. Two edits, saved between, can end elsewhere than one edit of both, as M3.4's stored coordinates already allow.

It depends on the file and the model alone, so every machine gets the same sketch in any order. "Didn't solve" is one of the solver's own answers. A worker that crashes or runs out of time in any of these solves is the sketch's error instead: otherwise a slow machine could build another part than a fast one.

### 6.3 Its size

Fixed values add no unknowns, so a sketch may hold to as many elements as the worker's message has room for: 10,000 values (`MAX_SKETCH_VALUES`; a `point` or `center` takes 2, a `circle` 3, a `line` 4, on top of the sketch's own) and 10,000 pieces of geometry. The gate counts both, as it counts them today, so references need no limit of their own.

A carry costs its number of solves: 3 where nothing turned, a few more where something did.

### 6.4 Sides

M3.3's check stands: a solve that leaves a `point_line_distance` or a line's `tangent` on the other side of its line is refused as `invalid_result`, naming the constraint. References need nothing added.

## 7. The rebuild

### 7.1 In rounds

A sketch with references waits for the solids its names can be in, exactly as a face sketch waits for its face (docs/ports/attacher.md, *In rounds*). When those are built and described:

1. its frame is found, if it's on a face;
2. its references are found in the element maps, as a fillet's edges are, and placed: a vertex or a centre p at ((p − o)·x, (p − o)·y), a straight edge by its two ends, a circle's radius as it is;
3. it's solved.

What sweeps it is planned after that, as for a face sketch. Each plan is a function of the document and what the rounds before it placed, so the result doesn't depend on which thread finishes first.

**This is the largest change in the code.** Today the sketches a feature sweeps are solved before the first step is planned (`Plan::sketches_of`), since nothing they need comes from the kernel. One with references is solved inside its round, off the thread that plans, so that a slow solve never holds up a branch it isn't on.

### 7.2 Keys

The sketch's solve key holds each reference's stored values, as the file writes them, and its placed values, by their bits. It never holds the name, the solid, or anything else of the model, as a faces step holds a frame and not a face's name.

So an upstream edit that leaves the edge where it was solves nothing again and rebuilds nothing that hangs on the sketch: a fillet on another edge, or a pocket elsewhere, costs the lookup. An edit that moves the edge solves this sketch, and what's built on it is keyed by the new coordinates, as ever. An edit that only makes the edge longer moves one of a line's two points, so the sketch is solved again and the file has a new number to hold; the sketch comes out as it was, since every constraint is met already, and what's built on it keeps its key.

### 7.3 Refusals

No error code is added. **The gate,** each `invalid_input`, naming the sketch and the field:

| Refusal | Parameter |
|---|---|
| An ID that isn't one, or that the sketch has already | `references.<i>.id` |
| A `type` not one of the four; a field missing or extra; `along` on anything but a `line` | `references.<id>.type`, `references.<id>.<field>` |
| An `element` that isn't a name, or names the wrong kind: `point` takes a vertex, the others an edge | `references.<id>.element` |
| A maker that isn't a feature before the sketch, the sketch's own features included | `references.<id>.element` |
| The same element and `type` twice | `references.<id>.element` |
| A last place that isn't finite, or past a kilometre; a line's two points 1e-7 mm apart or less; a radius a circle can't have | the field |
| A curve drawn between references whose last places are within 1e-7 mm, as the gate has it for points; an arc on three whose last places aren't on one circle, to 1e-7 mm | the curve |
| A constraint that names nothing the solve can move; a `line` in `equal` or as `midpoint`'s line | the constraint's, as today |
| More values or geometry than the solver takes, the references counted | `references` |

**The rebuild,** naming the sketch; what's built on it is blocked:

| Refusal | Code | Parameter |
|---|---|---|
| A name that finds nothing, or finds an element by an unstable name | `reference_broken`, with candidates | `references.<id>.element` |
| An element that isn't its type's, or isn't as seen: a `line` whose edge is an arc; a straight edge seen end-on, 1e-7 mm long or less; a circle tilted, or seen edge-on | `invalid_input` | `references.<id>.element` |
| A line square to its `along` | `reference_broken`, the other axis as candidate | `references.<id>.along` |
| A curve made `tangent` to an edge that its own end, a `point`, lies on, to 1e-7 mm | `invalid_input`, in the words the gate has for the same pair | the constraint |
| A reference seen more than a kilometre from the sketch's origin on either axis | `invalid_input`, as a sketch's point is | `references.<id>.element` |
| Two references a curve joins, now within 1e-7 mm of each other | `invalid_input`, naming both and the curve | the curve |
| An arc on three references that are no longer on one circle, to 1e-7 mm | `invalid_input`, saying how far off | the arc |
| A move the sketch can't be carried through, or a sketch that doesn't solve where its references last were (section 6.2) | `solve_failed`, its elements the references that moved, its cause the solver's answer | `references` |
| A solid the names can be in failed, or was blocked | blocked | |

- **Every broken reference is reported at once,** the first hundred and their number.
- **A candidate is never applied.** Candidates are the elements that share the broken name's sources, as a fillet's are, and only those of the right kind. They're listed once every solid live at the sketch's place has settled, so they don't depend on which thread finished first.
- **Nothing is solved.** A sketch without the constraints that name the broken reference is another sketch. FreeCAD solves it against the old place and calls it valid (section 1.7); SolidWorks marks it dangling and counts an error (section 4.1). Silico's `sketch` read gives the reference's place now as null, with the problem, and the file's numbers under `stored`, so the app can still draw where it was.
- **It heals by itself** when the edge is back, since the file still has the name, as FreeCAD's does by its mapped name.

A vertex that a chamfer took:

```json
{"code": "reference_broken", "message": "references.ra000002.element, \"p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000002)\", names no element of a solid live before sketch s0000002: an edit before it removed or remade the element", "feature": "s0000002", "elements": ["ra000002"], "elements_total": 1, "parameter": "references.ra000002.element", "cause": null, "suggestion": "name one of the candidates, or remove the reference and what names it", "candidates": ["c0000001.chamfer.Vertex(…)", "c0000001.chamfer.Vertex(…)"], "ranking": [], "advice": null}
```

A hole's rim after the sketch's face was tilted:

```json
{"code": "invalid_input", "message": "references.ra000001 takes h0000001.hole.Edge(…) as a circle, but its plane is tilted 30° from the sketch's, so it's seen as an ellipse, which a sketch can't hold", "feature": "s0000002", "elements": ["ra000001"], "elements_total": 1, "parameter": "references.ra000001.element", "cause": null, "suggestion": "take its center instead, which is seen as a point from any side", "candidates": [], "ranking": [], "advice": null}
```

(Each `…` stands for the rest of a name, written whole in the error. The words are a proposal.)

### 7.4 A child of what it names

Two lists change. `Operation::stored_names`, the names a feature holds, gains each reference's element, and `Operation::uses`, the features it uses, gains the features those names begin with, as it has a construction plane's. What reads them then treats a sketch with references as it treats a face sketch:

- **The timeline** lists the makers among the sketch's inputs.
- **A move** of the sketch before a maker, or of a maker after the sketch, is refused, naming both.
- **A removal** of a maker is refused while the sketch names it, listing the sketch, unless the reference goes in the same transaction first.
- **Suppressing** a maker suppresses the sketch and what's built on it; unsuppressing the sketch brings its makers back (docs/ports/suppression.md).
- **A cycle** can't be written: a name's maker is always before the sketch.

SolidWorks calls the sketch a child, and refuses the same moves (section 4.1).

### 7.5 Patterns, drift, and what a commit writes

- **A pattern or mirror copies the solid,** not the sketch (docs/ports/patterns.md), so a copy of a pocket held to an edge is a copy of that pocket. A copy isn't held to the edge nearest it: no pattern solves a sketch again for an instance (docs/ports/patterns.md).
- **A sketch has no fingerprint,** and gains none. Its stored solve does the work of one.
- **Drift** compares each reference's stored place with where it is, bit for bit, and names the reference, beside the points that moved.
- **A commit** writes new solves for what its edits reached, and a sketch is reached when a feature it uses is (docs/design/m4.1-command-api.md, *What an edit reaches*). So an edit of the block's width writes the new places of every sketch held to it, with their points. That's more lines in the diff than today, and each is a number that did change.
  - **One more thing reaches it.** A draft moves an edge and leaves its name alone (docs/ports/draft.md), so a name's maker isn't always what moved it. A sketch is also reached when a solid its references can be in is: one live at its place and made from a name's maker. Without that, changing a draft's angle would leave drift after an ordinary commit.
- **An edit by hand** upstream leaves the sketch's places stale, as it leaves fingerprints stale. `silico check` says so and `silico fmt` accepts them.

### 7.6 Does the number reach the kernel exactly?

**A corner on a vertex does. A radius held to a rim is only promised to 1e-10 mm.** Both are far inside what a typed dimension can do: a dimension is written to six decimals, so it misses a rim whose radius isn't a round number by up to 5e-7 mm. For a rim of radius √50 the typed 7.071068 is 1.88e-7 too big.

| What | Reaches the kernel |
|---|---|
| A line's or an arc's end on a `point`; a circle's or an arc's centre on a `center` | As the reference's own two numbers. No solve touches them |
| Placed on an origin plane, or a face whose normal is an axis exactly | The same bits as the vertex: the placing only picks coordinates and their signs |
| Placed on a slanted face or plane | To rounding, into the sketch's frame and out of it: at most 6e-14 mm at 100 mm and 7e-13 at a metre, in 200,000 random points |
| A radius held `equal` to a rim | The solver's, promised to 1e-10 mm |
| A point `on` an edge, or at a typed distance from one | The solver's, to 1e-10 mm |
| An arc between its ends | By its centre, radius, and angles, within 1e-7 mm of its ends, as any arc of a sketch is |

Does that settle the wrong solids the study of rounded parts found? **It removes one way into them, and it isn't a cure.** With the corner on the vertex itself there's no rounded number between them. But one of its cases, a slanted side drawn exactly through the rim's corner, goes wrong at an offset of 0 too. The study's own count, of the same designs with full coordinates and with rounded ones, says how much this buys.

Nothing is written over the solver's answer to make a radius the edge's own bits (decision Q10). It could be, without touching the format, if a case shows 1e-10 mm matters.

### 7.7 What needs the kernel, and what doesn't

**Nothing in the first cut does.** `describe` already gives a vertex's point, a straight edge's ends, and a circular edge's centre, normal, and radius, and the construction planes read the same. The placing, the solve, the lookup, and the refusals are the core's, on f64 in a fixed order, so they're the same on both platforms and no stress reference moves.

These would need a request that doesn't exist:

- an ellipse's directions, which `describe` doesn't report, if sketches ever have ellipses;
- any other curve's projection (`BRepOffsetAPI_NormalProjection`);
- where the sketch's plane cuts a face (FreeCAD's intersection, Fusion's *Intersect*, SolidWorks' *Intersection Curve*);
- a curved face's outline as seen.

## 8. Not in the first cut

Each can be added without changing what a file already holds:

- **A planar face or a construction plane seen edge-on, as a `line`.** SolidWorks takes both. It needs only the core.
- **An earlier sketch's points and curves** (SolidWorks' "a curve from another sketch", its *Convert Entities* of a sketch contour). `element` has room for the name, `s0000001.sketch.Edge.<id>`, which the grammar already writes. It needs sketches solved in timeline order.
- **An edge's `end`,** whatever vertex it has (section 5.6).
- **Trimming and extending to an edge** that hasn't been converted. FreeCAD's externals cut; Silico's axes don't. Converting the edge as construction first gives the cut.
- **Ellipses, other curves, sections, and outlines** (section 7.7).
- **Fusion's edges projected by themselves** when a sketch starts on a face. It puts references in a file that nobody asked for. The canvas can offer the edges without that.
- **Frozen references** (FreeCAD's *Frozen*, Fusion's *Break Link*). Removing the reference and keeping the points where they are says the same.
- **Repair by search or by a replacement picked** (SolidWorks' *Replace*, Fusion's *Re-Link*). Setting `references.<id>.element` to a candidate is that repair, and every constraint keeps its reference.

## 9. The app, in words

Its look is an HTML prototype for the maintainer to approve. What it has to do, behaviour as SolidWorks', visuals as Fusion's:

- **No step first.** In sketch mode the model's edges and vertices can be picked wherever a sketch entity can: by Smart Dimension, by the constraint buttons, and by a drawing tool's click, which ends a line on a vertex as it ends one on a point. The reference is added in the same edit, as one undo step. FreeCAD and Fusion make the person project first; FreeCAD's main has just stopped (`999fed9c4e`).
- **Hovering** an edge or a vertex lights it as the canvas does today, and only what can be taken lights. What can't says why, as an unstable name does.
- **Converting:** edges, or a face for all its edges, then OK. SolidWorks calls it *Convert Entities* and Fusion *Project*; the prototype settles which word the button has.
- **References are drawn** where the element is seen, in the colour Fusion gives projected geometry (purple), and the Sketch Palette can hide them. One nothing names any more is still listed, and can be deleted.
- **A broken one** is drawn where it was last seen, marked as SolidWorks marks a dangling item, with its problem and its candidates, each lit in the canvas as it's hovered. Choosing one is the repair.
- **Edges behind the sketch's plane, or hidden,** can be taken, by Select Other, as anything behind something is.

## 10. Hostile cases

| Case | What happens |
|---|---|
| A straight edge seen end-on | Refused as a `line`, naming the edge, suggesting its vertex as a `point`. FreeCAD gives a point |
| A circle seen edge-on, or tilted | Refused as a `circle`; its `center` still works. FreeCAD gives a segment, or an ellipse |
| An edge that becomes another kind (a side becomes an arc) | Refused, saying what it is now. The name still finds it, but the file says `line` |
| A sketch that names an edge of its own pad, or of anything built on it | The gate refuses it: the maker isn't before the sketch |
| Two sketches, each naming the other's pad | One of them must be first, so its name is refused the same way |
| A feature inserted, moved, or removed so that a maker is no longer before the sketch | The timeline's edit is refused, naming both |
| An edge split in two by an edit upstream | Its name finds nothing: `reference_broken`, both pieces as candidates (`M1/2`, `M2/2`). For a `line` either piece is right, and Silico still doesn't choose |
| A seam edge (a cylinder's own line from rim to rim) | Taken: its name is stable and its place doesn't change. Planes and patterns take one too. A whole circle's one vertex, where the seam meets it, likewise |
| An unstable name | Refused when it's stored and at every rebuild, as for a fillet's edge |
| An edge that moved by more than the sketch's own size | Carried from where it was last seen (section 6.2): in the copy of the solver, 50 metres past a dimension of 5 mm |
| An edge turned square to its `along` | Refused at the square; past it, section 5.3 |
| Two vertices, one behind the other, both taken | Allowed: two places that coincide. A profile that uses both is refused, naming both, and a `symmetric` between them is refused after the solve |
| Hundreds of references | Each is a lookup and a few multiplications, on solids described once each. None adds an unknown (section 6.3) |
| The sketch's own plane edited: its `x`, `reversed`, another face | Every reference is seen in a new frame at once, and the sketch is carried along like any other move, so a hand edit and a command give one part. A quarter turn is as far as that goes. `reversed` sends every reference across the sketch's y axis: a sketch held from two is mostly refused, and one that hangs from a single corner keeps its direction in the sketch, the mirror of what it was in space |
| A reference repaired: `references.<id>.element` set to a candidate | Its last place is kept, so the sketch is carried from the old element's place to the new one's, sides kept. Giving the whole reference with its place left out is the other choice |
| A reference that nothing names | Allowed, and it must still be found: it's what the file says. The app lists it, so it can be deleted (section 9) |
| A last place edited by hand to nonsense | Finite and within a kilometre, it's where the carry starts, so the sketch solves there or is refused, and `check` reports drift |

## 11. Tests and hand values

Expected values are by hand; none comes from Silico.

**The block.** 40 × 30 × 10, `s0000001` on `xy` with its corner at the origin, padded. On its top face a Ø6 circle 5 to the left of the right edge (`ra000001`) and 15 up from the front edge, pocketed through:

| Width | Hole's centre | Volume |
|---|---|---|
| 40 | (35, 15) | 12000 − 90π = 11,717.256661 |
| 50 | (45, 15) | 15000 − 90π = 14,717.256661 |
| 30, in one edit | (25, 15) | 9000 − 90π = 8,717.256661 |
| 34, in one edit | (29, 15) | 10200 − 90π = 9,917.256661 |

- **At 40** the centre of mass is ((240000 − 3150π) / (12000 − 90π), 15, 5), x = 19.638042.
- **The kernel's order.** The same edge described with its ends swapped is placed to the same bits, for the block's and for 1,000 random slanted ones; and, with the fake kernel giving the edge the other way round, the sketch's solve, its key, and its drift are the same.

**The tab,** on the top face: a rectangle whose one side is a line from the vertex at (40, 0), `horizontal`, 10 long. At width 60 in one edit its end is at x = 70, not 50.

**The carry,** each from 40 in one edit, on the real worker:

| | 6 | 20 | 30 | 60 | 80 | 100 | 400 |
|---|---|---|---|---|---|---|---|
| The hole, 5 inside the edge | 1 | 15 | 25 | 55 | 75 | 95 | 395 |
| A circle of radius 5 tangent to the edge, inside it | 1 | 15 | 25 | 55 | 75 | 95 | 395 |
| The tab's end, 10 out from the corner | 16 | 30 | 40 | 70 | 90 | 110 | 410 |
| A point 5 out from the corner, stored at 45 | 11 | 25 | 35 | 65 | 85 | 105 | 405 |

- **Turned too:** the block's side drawn at 15°, 45°, and 80° from where it was (at 90° it's square to its `along`, and refused), a point 5 in from it and 15 along it from the corner: the same distances, on the same side.
- **It's the carry that does it:** with the last place edited to the new one, so that nothing is carried, the hole at 30 and at 20 is refused for its side, the tab at 60 ends at 50, and the point at 50 stays at 45.
- **Refused, not wrong:** a point 30 from one corner and 25 from another, the corners then moved 60 apart; and a sketch that has no answer where its references last were, but has one where they are.
- **Each row of section 6.2's table** has a case in which a plain solve from the file takes the other place and the carry doesn't.
- **One of the solves killed, and one hung:** the sketch's error, and no part.
- **The draft:** a sketch held to an edge of a drafted block, the angle changed by a command and committed: `check` is clean.

**The rim.** A cylinder of radius √50 = 7.0710678118654755, made by a corner at (5, 5), and a circle converted from its rim, padded 15: 750π = 2,356.194490. The converted circle's centre is the rim's by its bits. Its radius is within 1e-10 of the rim's own, as `describe` gives it.

**A converted face.** The top of a 40 × 30 block with a Ø6 hole, its face converted and padded 5: 6000 − 45π = 5,858.628331, six faces and the hole's wall. Without the hole nothing is left to solve: the sketch reads fully defined, its corners the vertices' bits.

**A slanted plane.** On a plane through (10, 0, 0), (0, 10, 0), (0, 0, 10), those three vertices are seen (20/√6, 0) and (−10/√6, ±√50) from their centroid along the first of them, each pair √200 = 14.142136 apart. (The sketch's own origin and x follow the plane's frame, so the test compares distances.)

**Refusals:** each row of section 7.3, with its words; each hostile case of section 10.

**Keys:** a fillet on another edge of the block solves nothing again and rebuilds no step of the pocket; a change of width solves that sketch and no other; the same document cold, warm, and from the disk cache gives the same bytes; a sketch held to a pad of a sketch held to a pad takes a round each, in any thread order.

**Drift:** the block's width edited by hand to 50: `check` names `ra000001`, the points that moved, and the features' fingerprints; `fmt` writes them; `check` is then clean.

**FreeCAD's tests** as section 3 has them.

**The oracle** (protected; the maintainer adds its cases). FreeCAD 1.1.3 builds the same block, its sketch's externals added by geometry, as the harness already finds edges, and both are compared in volume, area, centre, box, and counts, at 40 and rebuilt at 50. Widths where FreeCAD's own start puts the hole on the wrong side can't be oracle cases, and are held by hand. Nor can a sketch held to a pad's corner through an edit, since FreeCAD loses the link (section 1.8): build it at each width instead.

## Proposed steps

**Proposed (2026-12-25). Its place in the order is the maintainer's to decide.** It needs stable names (M2.7), sketches on faces (M5.9), and the sketch commands (M5.10), all built. It needs nothing of M7 or M8. Bolted joints and assemblies don't wait for it. The parts people draw first do: a hole a set distance from an edge, a boss flush with a rim.

| Step | Needs | Builds | Done when |
|---|---|---|---|
| **EG.1** The document and the gate | The format agreed | `references` read, written, and in the schema; curves and constraints that name one; the gate's rules (7.3) and its count (6.3); `stored_names` and `uses`, so timeline, moves, removals, and suppression follow. A sketch with references is refused at rebuild, naming it, until EG.2 | Each gate refusal with its words; a file without `references` the same bytes; a round trip of one of each `type`; the timeline's edits refused as 7.4 says |
| **EG.2** Placed and solved | EG.1 | The lookup and the placing (7.1), the solve in its round, the carry (6.2), the key (7.2), the rebuild's refusals, drift, `Model::saved` and a commit's reach (7.5), `fmt`'s flag for clearing last places, and the `sketch` read's references. `Translation::solve` checks an answer by solving it again as a load of the file would: that load has the placed values, and is skipped only if the references' places are the file's as well as the points' | Section 11's block, tab, rim, slanted plane, and carry, on the real workers; its keys and drift; both platforms the same bytes |
| **EG.3** The commands | EG.2 | `sketch_add` with references (`along` and the last place filled in), `sketch_remove`, `sketch_merge` and `sketch_unjoin` with one, `set_field` of `references.<id>.element` as the repair, and of a whole reference with its place left out, a drag beside one, and the MCP tools and docs/mcp.md | An agent puts a hole 5 from an edge, changes the width, and finds it 5 from the edge, in a recorded session |
| **EG.4** Convert | EG.3 | The command that converts edges and faces (5.6), and *Project* in the core's sketch tools; Smart Dimension and the constraint tools taking a model element (headless) | Section 11's converted face and rim; each refusal |
| **EG.5** The oracle | EG.2; the maintainer's cases | The harness adding externals to FreeCAD's sketches; the cases; FreeCAD's TNP case written (section 3) | Every case agrees with FreeCAD 1.1.3 |
| **EG.6** The app | EG.4; the prototype approved | Section 9 | The block's hole placed by clicks alone, and the repair of a broken reference |
| **EG.7** Later kinds | Whoever needs one | Section 8's first three | Each with its own hand values |

EG.1 to EG.3 are the least an agent can use. A person needs EG.6.

## Decisions

Ruled by Fable on 2026-12-25, in a fresh agent, under the maintainer's standing brief. **Each is open to his veto.** Nothing here is built, so all of it can be reversed by an edit of this note.

| | Question | Ruled | Instead of |
|---|---|---|---|
| Q1 | How a document holds a reference | A list in the sketch, `references`, each with an ID (5.1) | The name written in each constraint; FreeCAD's stored projection, solved against as if current |
| Q2 | Whether the document says what the element is taken as | Yes, `type`: `point`, `center`, `line`, `circle` (5.1) | Read from the element at each rebuild |
| Q3 | How a corner is put on a vertex | The curve names the reference (5.4) | A coincidence of the sketch's own point |
| Q4 | What converting makes | Ordinary curves on references, held to the vertices (5.6) | A second kind of curve, or curves with an *On Edge* relation |
| Q5 | Which way a line points | A stored axis, `along` (5.3) | The kernel's order of the edge's ends; the ends named in order |
| Q6 | A reference that's gone | The sketch fails whole, with candidates (7.3) | Solving without it, or against the old place |
| Q7 | A projection that isn't a line, circle, or point | Refused (7.3) | An approximation; ellipses |
| Q8 | What can be named first | Vertices, straight and circular edges of any live solid (5.2) | Earlier sketches' curves as well |
| Q9 | Constraints between fixed things, and limits | Refused; the solver's own limits, counted at the gate (5.5, 6.3) | A driven dimension allowed; a cap of its own |
| Q10 | A radius equal only to 1e-10 mm | Accepted (7.6) | The edge's bits written over the solver's |
| Q11 | Seam edges | Taken (section 10) | Refused |
| Q12 | An edge that moved since the last save | The file holds where it was last seen (6.2) | Left refused or silently wrong; from the session's memory; a signed row for one form |
| Q13 | How the solve gets from there to here | The carry: steps on fixed values, each taken only if nothing turned, or refused; a `line`'s last place its edge's two ends (6.2) | The references as unknowns, ruled first and wrong on the real solver; equal steps; refusing every move that turns something; a point and a direction for a line |

**Hard to reverse once files hold it:** the list, its keys, and its IDs; the four words and what they mean; `along`; the last place, its keys, and that it's never a result; curves that name a reference, whose ID then stands in names downstream; and seams.

**Least sure,** by the ruling's own word: `along` (Q5). It ties a line's direction to the sketch's frame, so a body that a parameter turns in its own plane is refused as its edge passes the square. And the carry on Silico's own sketch worker, which hasn't run it. FreeCAD's build of the same solver has (section 6.2).

**Not ruled, and settled in EG.3:** what an edit does to a sketch whose references moved since its last save. An agent reads the sketch as solved, adds a hole where it sees room, and the file's other numbers are from before the move; the carry would then take the new hole along by a move it has already had. The recommendation: an edit first brings the sketch's own numbers up to the solve it was read from, as a drag's release does. The same looks possible today after a dimension's edit, with no reference; that's read from the commands' design, not run.

**Only the maintainer's:**

- where these steps go in the roadmap;
- D2, his own decision, widened (5.4);
- **a new kind of refusal:** a sketch refused for how far the model moved in one edit, with nothing wrong in either. And the carry's four numbers (the first step of 1/1024, the eighth of a turn, 100 solves, 2⁻³⁰), the first of their kind in the core. They choose between exact answers or refuse; they never round one. Changing one later could move a saved sketch, which would show as drift;
- the file holding where a part of the model was last seen, the first such value outside a fingerprint. It's checked as drift and isn't geometry in the sense of invariant 6, but ARCHITECTURE.md's "Sketches store solved coordinates" widens with it;
- the protected files below.

No invariant of ARCHITECTURE.md changes. Its *Document model* and *Topological naming* each need a sentence. No naming scheme changes: a corner on a reference is named by the reference's ID, as one on a point is by the point's.

## Protected files the steps touch

For the maintainer's approval, each by addition:

- `crates/silico-core/tests/contract/document-schema.json`: `references`, and curves that name one.
- `crates/silico-core/tests/contract/commands/` and its examples: `sketch`, `sketch_add`, `sketch_remove`, `sketch_merge`, `sketch_unjoin`, `drag_begin`, `drag_end`, the snapshots that hold the document's types (`add_feature`, `remove_feature`), and one for the conversion; `crates/silico-mcp/tests/contract/tools.json`.
- `tests/golden/`: a document with one of each `type`.
- `tests/oracle/`: the cases of EG.5, and their entries in `tests/determinism/oracle-reference.json`.
- Not changed: the naming schemes, `warning-codes.txt`, and the stress references.
