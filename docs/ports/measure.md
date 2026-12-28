# Measurement

What FreeCAD's Measure module measures, for each kind of element and each pair of kinds, and what it refuses (what `distance` and `angle` mean in Silico is decided: *Decided (Fable, 2026-10-23)*, below): the study for M4.5 (Measurement, docs/roadmap/m4-mcp.md), which measures elements by stable name: the least distance between two elements and the points where it's met, the angle between two planar faces or two lines, an edge's length, a circle's or a cylinder's radius and diameter, a vertex's position, and a solid's mass properties.

Sources: FreeCAD **1.1.3**, the oracle's release (tag `145529fe74`, read at the tag from GitHub, since the maintainer's clone has no tags), its OCCT 7.9.3, and main at `876271d660` (2026-10-04) for history and for where main differs. 1.1.3 branched from main at `af2d42a4aa` (2025-11-13), and main has rewritten much of the module since, so this note describes 1.1.3's code and says where main differs. Every value quoted as observed was printed by the oracle (`freecadcmd`, scripts in `/tmp/measure-study/`), through the measure document objects (`Measure::MeasureDistance` and the rest) or `Measure.Measurement`, on `Part::Feature`s holding the shapes.

## What FreeCAD does

### Two front ends

- **`Measure::Measurement`** (`src/Mod/Measure/App/Measurement.cpp`, 2016). A list of references (object and sub-element) that `findType` sorts into one `MeasureType` (`Points`, `PointToPoint`, `PointToEdge`, `PointToSurface`, `PointToCircle`, `PointToCylinder`, `Line`, `TwoLines`, `TwoParallelLines`, `Circle`, `CircleArc`, `TwoCircles`, `CircleToEdge`, `CircleToSurface`, `CircleToCylinder`, `Edges`, `Plane`, `TwoPlanes`, `Cylinder`, `CylinderSection`, `TwoCylinders`, `Cone`, `Sphere`, `Torus`, `Surfaces`, `Volumes`, `Invalid`), by counting vertices, edges by curve type, faces by surface type, and solids. Any other shape (a wire, a shell, a compound) makes the whole list `Invalid` (`54c278c123`). Its methods (`length`, `delta`, `angle`, `radius`, `diameter`, `area`, `volume`, `massCenter`, `planePlaneDistance`, `lineLineDistance`, `circleCenterDistance`, `cylinderAxisDistance`) each act only on some types. QuickMeasure (the status bar's readout, `src/Mod/Measure/Gui/QuickMeasure.cpp`) picks which to show for each type; TechDraw's dimensions and Python's `Measure.Measurement` use it too.
- **The measure objects** (`MeasureBase` subclasses, since `36d16b2243`, 2024-01): `MeasureDistance`, `MeasureAngle`, `MeasureLength`, `MeasureArea`, `MeasureRadius`, `MeasurePosition`, and, in 1.1.3, the Python `MeasureCOM` (`src/Mod/Measure/MeasureCOM.py`). There is no `MeasureDiameter` in 1.1.3 (main adds it in `5e482a8310`, 2026-01; `addObject("Measure::MeasureDiameter")` fails on the oracle), no C++ `MeasureCOM` (main, `0034774e76`, 2026-09), and no mass-properties object (main, `aedd7645b1`, 2026-03). Each takes its elements as links, asks Part's handlers (`src/Mod/Part/App/MeasureClient.cpp`) for the geometry, and computes in `execute`. Each also has a selection gate, `isValidSelection`, that the GUI's Measure tool uses to decide which measure a selection makes. The gate isn't checked by `execute`: a measure object made from Python computes whatever its code computes for any element.

The gate sorts each element (`PartMeasureTypeCb`, 1.1.3):

| Element | Kind |
|---|---|
| Vertex | `POINT` |
| Edge on a line | `LINESEGMENT` (`LINE` on a datum) |
| Edge on a circle, closed or an arc | `CIRCLE` (1.1.3 never returns `ARC`) |
| Edge on a B-spline or Bézier with exactly 2 poles | `LINESEGMENT` (`de14265ba7`) |
| Other B-spline, Bézier, ellipse, hyperbola, parabola edge | `CURVE` |
| Edge on any other curve (offset, other) | `INVALID` |
| Face on a plane | `PLANE` |
| Face on a cylinder | `CYLINDER` |
| Any other face | `PLANE` if `GeomLib_IsPlanarSurface` finds it planar (to `AttachEnginePlane::planarPrecision`), else `SURFACE` (spheres, cones, tori, B-spline surfaces) |
| Shell | `SURFACE` |
| Solid | `VOLUME` |

Every result is in millimetres and degrees (FreeCAD's quantities), in the document's global coordinates: each element is taken with its object's global placement (`getLocatedShape`). Observed: a box placed at (100, 0, 0) and turned 90° about Z has its local (10, 0, 0) at (100, 10, 0).

### Distance (`MeasureDistance`)

Takes two elements. Gate: each `POINT`, `LINE`, `LINESEGMENT`, `CIRCLE`, `ARC`, `CURVE`, `PLANE`, or `CYLINDER`; so no sphere, cone, torus, or B-spline face, and no solid (main adds `SPHERE`, `TORUS`, `SURFACE`, `DISC`, `CONE` in `917aad2c5d` and `1b280a4d18`).

`execute`:

1. If both elements are edges (or wires) on circles, closed or arcs, the result is the distance between the **circles' centres**, with the centres as the two points (`distanceCircleCircle`, `04a6f38ec8`, forum t=91570, for measuring between holes). This is not the least distance: two circles that cross measure the distance between their centres (3, not 0), two concentric circles measure 0 (their least distance is the difference of their radii), two arcs of one circle measure 0, and two hole rims 20 apart, radii 3 and 4, measure 20 where their least distance is 13.
2. Otherwise `BRepExtrema_DistShapeShape(shape1, shape2)` with its defaults (precision `Precision::Confusion()`, 1e-7; one thread), and the result is its **first solution**: `PointOnShape1(1)`, `PointOnShape2(1)`, and their distance (`distanceGeneric`). If the extrema aren't done or there are none, it throws "Could not get extrema".
3. Main adds a third path for two datums (planes and lines treated as infinite, `1dee6f3393`).

The result: `Distance`, the two points `Position1` and `Position2`, and `DistanceX`, `DistanceY`, `DistanceZ`, the **absolute** differences of their coordinates. The least distance between finite elements is between the elements as bounded, not their infinite carriers: segments (0,0,0)–(10,0,0) and (5,−1,1)–(5,1,1) measure 1 between (5,0,0) and (5,0,1). A point inside a solid, measured to the whole solid, is at 0 (BRepExtrema counts the inside).

Where the least distance is met in more than one place (parallel faces that overlap, parallel edges), BRepExtrema gives several solutions and FreeCAD reports the first, which is OCCT's traversal order. Observed: a 10 mm box's bottom and top measure 10 between (0,10,0) and (0,10,10), the first of four vertex pairs.

`Measure.Measurement` measures distance differently by type: two vertices by their points; a vertex and an edge or face by BRepExtrema's first solution (`delta`, `length`); two parallel planes by the distance between the infinite planes (`planePlaneDistance`, "Nominal distance" in QuickMeasure); two parallel lines by the distance between the infinite lines (`lineLineDistance`); circles and cylinders by centres and axes (`circleCenterDistance`, `cylinderAxisDistance`, `0c4e125e44`). Two skew lines are `TwoLines`, for which `length` is the **sum of the two edges' lengths** (observed: 20 for two 10 mm lines) and `delta` is zero: it measures no distance between them.

### Angle (`MeasureAngle`)

Takes two elements. Gate: each `LINE`, `LINESEGMENT`, or `PLANE`; so straight edges and planar faces only (main adds `DISC`, `CYLINDER`, `CONE`).

Each element gives a direction and a location (`MeasureAngleHandler`, through `Part::VectorAdapter`):

- An edge: the chord from its first vertex to its last, normalized, whatever its curve. A closed edge has a zero chord and no direction. Location: its centre of mass (`BRepGProp::LinearProperties`).
- A face: if its surface is elementary (`Geom_ElementarySurface`: a plane, cylinder, cone, sphere, or torus), the surface's axis direction, reversed if the face is reversed: a plane's normal, but a cylinder's, cone's, sphere's, or torus's axis. Otherwise, if `GeomLib_IsPlanarSurface` finds the surface planar, its normal at the parameter range's corner. Otherwise no direction. Location: its centre of area.
- A vertex or a solid: no direction.

`execute` (1.1.3, from `1818911c5f`, backported): if the two directions are parallel or opposite within `Base::Precision::Angular()` (1e-12 rad), the angle is 0. Otherwise each direction is flipped to point away from the midpoint of the two locations (flipped only when its offset from the midpoint dotted with it is negative, so not when the two are perpendicular), and the angle between them is reported, from 0° to 180°. Before `1818911c5f` it was the plain angle between the two vectors, so it depended on which way an edge ran.

What that means, observed:

- Two planar faces measure the angle between their normals, each turned away from the middle of the two faces. For a convex solid that is the angle between the outward normals: 180° less the dihedral angle through the material. A wedge whose faces meet at 30° measures 150; where they meet at 60°, 120; two faces of a box, 90; a chamfer face meeting a top face at 135° through the material, 45. A reflex corner, the inside corner of an L-shaped block (270° through the material), measures 90, as the outside corner does. The result depends on where the faces' centres are, not only on their planes.
- Two lines measure from 0° to 180°: lines from a common point at 60° measure 60, at 120° measure 120, whichever way each edge runs, and the same 120 with a gap of 1 between them. But where an element's centre is the midpoint itself, its direction isn't flipped and the result depends on which way it runs: two segments crossing at 60° at their shared midpoint measure 59.99999999999999, or 120.00000000000001 with one reversed.
- A planar face and a line measure the angle between the line and the face's **normal**, not the plane: a line rising 30° from a plane measures 120, a line at 45° measures 135, a line along the normal measures 0, and a line parallel to the plane measures 90.
- Parallel and opposite directions measure 0, so two faces on opposite sides of a box measure 0.
- Directions closer than about 1.5e-8 rad measure 0, and near that the angle is coarse: `GetAngle` is `acos` of a dot product. Lines 1e-8 rad apart measure 0, 3e-8 rad apart 14% low, 1e-7 rad apart 4e-4 low.

From Python, outside the gate: a cylinder, cone, or sphere face measures by its axis (a cylinder's side against a box's bottom, 0); an arc measures by its chord (a quarter circle against a line, 135); a B-spline edge by its chord. A closed circle, a vertex, or a solid gives no direction, and the angle is **NaN, with the object's status valid**.

`Measure.Measurement::angle` measures only two lines (`TwoLines`: the smaller of the angle and its supplement, so 0° to 90°, `aeeb62d204`), three vertices (the angle at the second; but the third is read from the second reference's object, `objects.at(1)` with `subElements.at(2)`, since `92819be7fd`, so three vertices of three objects throw "Unknown C++ exception", observed), and the axes of two circles or cylinders. Two planes, planar or not, throw "Unexpected error for angle measurement"; parallel lines too; a face and a line throw "MeasureType is Invalid for angle measurement".

Main replaced 1.1.3's algorithm (`760a72c33c`, `165c08f9ff`, `a7ad0ebbc1`, `a48d5e2a15`): two faces measure π less the angle between normals oriented along the line between their centres, which reads 30 for the 30° wedge (read from the code, not run); a face and a line measure the line against its projection on the plane (main's test: a 45° line reads 45), except a line along the normal, which reads 0 or 180 (main's `EdgeParallelToFaceNormal`); cylinder and cone axes fold to the acute angle. The 1.1.3 oracle gives 135 for main's 45° case, 150 for its 30° axis-to-edge cases, and 135 for its 45° skew axes.

### Length (`MeasureLength`)

Takes one or more edges and reports the sum of their lengths. Gate: `LINESEGMENT`, `CIRCLE`, `ARC`, `CURVE`. Each length is `BRepGProp::LinearProperties(edge).Mass()` with OCCT's default integration (a fixed number of Gauss points). An element that isn't an edge stops the measure: "Cannot calculate length" (a face, a vertex, a whole solid, observed). The same edge given twice counts twice.

Default integration is exact for lines and circles but not for other curves. Observed: an ellipse of radii 6 and 3 measures 29.103517873432498 where its perimeter is 29.065344661643 (0.13% long; `Edge.Length`, which integrates to a tolerance of 1e-7, gives 29.065344661642655, and Simpson's rule with 200,000 intervals 29.06534466164364); a cubic B-spline measures 10.341933305648372 where it is 10.341939837467 (6e-7 short). `Measure.Measurement::length` computes lines from their ends, circles as radius times angle, and other curves with `GCPnts_AbscissaPoint::Length(curve)` without a tolerance, which gives the same 29.103517873432498 for the ellipse. An edge on a curve it doesn't handle throws "Measurement - length - Curve type not currently handled".

### Area (`MeasureArea`)

Takes one or more faces, shells, or solids and reports the sum of `BRepGProp::SurfaceProperties(shape).Mass()`, with default integration. Gate: `PLANE`, `CYLINDER`, `SURFACE`, `VOLUME` (a solid's whole surface: a 10 mm box measures 599.9999999999999). An edge or a vertex: "Cannot calculate area". The default integration is close on simple faces (a 10 × 10 square measures 99.99999999999999).

### Radius (`MeasureRadius`) and diameter

Takes one element. Gate: `CIRCLE` or `ARC`. 1.1.3's handler takes edges only: for an edge on a circle it returns the circle's radius, for any other edge it returns **0 as a valid result** (a line, an ellipse, a B-spline: observed 0 with the status valid; only the gate keeps them out). A face, even a cylinder's, is refused: "Cannot calculate radius". The handler returns the radius as a C++ `float` (`getRadius`), so 1.1.3 rounds every radius to single precision: observed, a circle of radius 1/3 measures 0.3333333432674408, of 0.1 measures 0.10000000149011612, of 123.456789 measures 123.456787109375. Main returns a double and adds faces (`356fe85d01`, `f153960396`, `1b280a4d18`).

`Measure.Measurement::radius` is exact (a double from the geometry) and takes more: a circle or arc edge, a cylinder face whole or a section (observed: a hole's wall, 3; half a cylinder, 5), a sphere face, and a torus face (its **minor** radius: observed 2 for a torus of radii 10 and 2). A cone face or a disc in 1.1.3 gives 0 with "Invalid References3D Provided" on the console.

There is no diameter object in 1.1.3. `Measurement::diameter` is twice the radius for a closed circle and a whole cylinder only; QuickMeasure shows "Diameter" for those two and "Radius" for an arc, a cylinder section, a sphere, and a torus. `diameter` isn't reachable from Python in 1.1.3 (not in `Measurement.pyi`), so it wasn't run on the oracle. Main's `MeasureDiameter` is twice its radius handler's value, for circles, arcs, cylinders, discs, spheres, and tori (a torus's tube).

### Position (`MeasurePosition`)

Takes one vertex and reports its point (`BRep_Tool::Pnt`, placed). Gate: `POINT`. An edge or a face: "Cannot calculate position".

### Centre of mass (`MeasureCOM`, Python in 1.1.3)

Takes one element, or a whole object, and reports `CenterOfMass` of the shape: for a solid, `BRepGProp::VolumeProperties` with default integration (`TopoShapeSolidPy::getCenterOfMass`); for a shell or face, the centre of area; for an edge, the centre of length. Gate: a sub-object with a `CenterOfMass` attribute. `execute` returns without setting anything when the shape has none, which is any compound, so a vertex, a compound of two solids, and a compound of **one** solid all **leave the result at (0, 0, 0) with the status valid** (observed). The last is the common case: a boolean's result is a compound of one solid (the tori's common below is one), so `MeasureCOM` on a boolean feature as a whole gives (0, 0, 0); on its `Solid1` it gives the solid's centre. Observed values: a box (5, 5, 5); a frustum of radii 5 and 2, height 10, at z = 3.6538461538461537 (analytic 3.653846153846154).

`Measure.Measurement::volume`, `area`, and `massCenter` take solids (`Volumes`) and add them up, with default integration. A whole object whose shape is a compound of one solid is taken as that solid (the tori's common measures 12.358402952815341, centre (1.099992541373971, −1.08e-5, −8.76e-6), observed); a compound of two solids is `Invalid`, so its volume is 0 with "measureType is not Volumes" on the console (observed).

### What FreeCAD refuses, and how

FreeCAD refuses in three ways, and only the first two say so:

1. **The gate.** The GUI's Measure tool never makes a measure the gate rejects. Nothing is reported; the tool picks another measure, or none.
2. **An error from `execute`**, which marks the object invalid with a message: "Submitted object(s) is not valid", "No geometry element picked", "Could not get shape" (an element that doesn't exist, observed for `Face99`), "Could not get extrema", "Cannot calculate length", "Cannot calculate area", "Cannot calculate radius", "Cannot calculate position". The message names neither element. The measure's value keeps what it was (a new distance's points stay at their defaults, (0,0,0) and (0,1,0)).
3. **A silent wrong value**, with the status valid: an angle of NaN, a radius of 0, a centre of mass never set, and from `Measure.Measurement` a 0 with a line on the console.

### The element-kind matrix (1.1.3)

Single elements. "Gate" is what the Measure tool offers; "computes" is what `execute` gives for it.

| Element | Length | Area | Radius | Position | Centre of mass |
|---|---|---|---|---|---|
| Vertex | refused (error) | refused (error) | refused (error) | the point | nothing set, no error |
| Straight edge | its length | refused (error) | gate refuses; computes 0 | refused (error) | centre of length |
| Circle or arc edge | its length | refused (error) | radius, rounded to float | refused (error) | centre of length |
| Ellipse, B-spline, other curve | default integration (0.13% off on an ellipse) | refused (error) | gate refuses; computes 0 | refused (error) | centre of length |
| Planar face | refused (error) | its area | refused (error) | refused (error) | centre of area |
| Cylinder face | refused (error) | its area | refused (error); QuickMeasure: radius, diameter if whole | refused (error) | centre of area |
| Sphere, torus face | refused (error) | its area | refused (error); QuickMeasure: radius (torus: minor) | refused (error) | centre of area |
| Cone, B-spline face | refused (error) | its area | refused (error); QuickMeasure: 0 | refused (error) | centre of area |
| Solid | refused (error) | whole surface | refused (error) | refused (error) | centre of volume |

Pairs:

| Pair | Distance | Angle |
|---|---|---|
| Vertex, vertex | the two points | gate refuses; computes NaN |
| Vertex, edge or face | least distance (BRepExtrema's first solution); gate refuses sphere, cone, torus, B-spline faces | gate refuses; computes NaN |
| Straight edge, straight edge | least distance between the segments | 0 to 180, oriented from the midpoint of their centres, the same with or without a common vertex; parallel or opposite, 0; segments crossing at their shared midpoint aren't flipped, so 60 or 120 by which way one runs |
| Circle or arc, circle or arc | **centre to centre** | gate refuses; computes by chords, NaN for a closed circle |
| Other edge pairs | least distance | gate refuses; computes by chords |
| Edge, face | least distance; same face limits | straight edge and planar face: the angle between the line and the **normal**; others gate-refused |
| Planar face, planar face | least distance between the bounded faces | the angle between normals oriented away from the faces' midpoint: 180 less the dihedral angle at a convex edge; 90 at a reflex 270° corner |
| Curved face, any face | least distance (gate: cylinders only) | gate refuses; computes by the surface's axis, NaN for B-spline surfaces |
| A solid, anything | gate refuses; computes (0 for a point inside) | NaN |

## Edge cases, measured on the oracle

A is a 10 mm box at the origin (Face1 x = 0, Face2 x = 10, Face3 y = 0, Face4 y = 10, Face5 z = 0, Face6 z = 10). Distances through `MeasureDistance`, angles through `MeasureAngle`.

| Case | FreeCAD 1.1.3 | Exact |
|---|---|---|
| A's bottom and top | 10, (0,10,0) to (0,10,10) | 10; met over the whole face |
| A's Face2 and a box 10 beyond it | 10, (10,0,10) to (20,0,10) | 10 |
| Parallel faces that don't overlap: A's top and a box at (25,25,5) | 21.79449471770337, (10,10,10) to (25,25,5) | √475 = 21.794494717703369 |
| Adjacent faces, A's Face1 and Face3 | 0, at (0,0,10) | 0, along an edge |
| Crossing faces, A's top and a box at (5,5,5) | 0, at (5,10,10) | 0 |
| A face and itself | 0 | 0 |
| Faces 1e-9 apart | 1.000000082740371e-9 | 1e-9 (the gap rounds at 10.000000001) |
| Skew lines (0,0,0)–(10,0,0) and (5,−5,3)–(5,5,3) | 3, (5,0,0) to (5,0,3) | 3 |
| Segments (0,0,0)–(10,0,0) and (5,−1,1)–(5,1,1) | 1, (5,0,0) to (5,0,1) | 1 |
| Parallel segments 2 apart | 2, (0,0,0) to (0,2,0) | 2; met along their length |
| Collinear segments with a gap of 10 | 10 | 10 |
| Crossing segments | 0, at (5,0,0) | 0 |
| A circle of radius 5 at the origin and the line x = 10 | 5, (5,0,0) to (10,0,0) | 5 |
| Circles of radius 5, centres 3 apart, crossing | **3**, the centres | 0 |
| Concentric circles, radii 5 and 2 | **0**, the centres | 3 |
| Two quarter arcs of one circle | **0**, the centre | 7.0710678 (opposite quarters) |
| Hole rims, radii 3 and 4, centres 20 apart | **20**, the centres | 13 (`distToShape`) |
| The two holes' walls (cylinder faces) | 13 | 13 |
| A vertex 10 above A's top's middle, to the top | 10, (5,5,20) to (5,5,10) | 10 |
| A vertex beyond the top's corner, to the top | 12.24744871391589, to the corner (10,10,10) | √150 |
| A vertex inside A, to A's top | 5 | 5 |
| A vertex inside A, to A as a whole | 0 | 0 (inside) |
| A small box inside a big one, whole solids | 0 | 0 (inside) |
| A cylinder's side (r 5) and a box face at x = 20 | 15, (5, −1.2e-15, 10) to (20,0,10) | 15 |
| A sphere's face (r 5) and that box face | 15 (main's `testCurvedFaceDistance`) | 15 |
| An element that doesn't exist | "Could not get shape", 0 kept | refused |
| Wedge faces meeting at 30° | **150** | 30 through the material |
| Wedge faces meeting at 60°, at 90° | 119.99999999999999, 90 | 60, 90 |
| Lines from one point at 60°, either running backwards | 59.99999999999999 | 60 |
| Lines from one point at 120° | 120.00000000000001 | 120 |
| The same lines with a gap of 1 between them | 120.00000000000001 | 120, or 60 between the lines |
| Segments crossing at 60° at their shared midpoint; one reversed | **59.99999999999999; 120.00000000000001** | 60 (or 120), whichever way they run |
| A chamfer face and the top it meets (135° through the material) | 45 | 135 through the material, 45 between the planes |
| An L-shaped block's inside corner (270° through the material); its outside corner | **90**; 90 | 270 through the material, 90 between the planes; 90 |
| Skew perpendicular lines | 90 | 90 |
| Parallel lines, opposite lines, collinear lines | 0 | 0 |
| A plane and a line rising 30°, either order | **120** | 30 |
| A plane and a line rising 45° (main's `testFaceEdgeLineToPlane`) | **135** | 45 |
| A plane and a line along its normal | **0** | 90 |
| A plane and a line parallel to it | **90** | 0 |
| A cylinder's side and A's bottom | 0 (by the axis) | gate refuses |
| A quarter arc and a line | 135 (by the chord) | gate refuses |
| A closed circle and a line; a vertex and a line; two solids | **NaN**, valid | refused |
| Lines 1e-8 rad apart; 3e-8 | 0; 1.4787793334710982e-6° | 5.729577951308232e-7°; 1.7188733853924696e-6° |
| A line, a circle (r 5), a quarter arc, lengths | 10, 31.41592653589793, 7.853981633974483 | 10, 10π, 2.5π |
| An ellipse (6, 3), length | **29.103517873432498** | 29.065344661643 |
| A cubic B-spline, length | 10.341933305648372 | 10.341939837467 |
| A face's length | "Cannot calculate length" | refused |
| A cylinder's side (r 5, h 10), a sphere (r 5), a torus (10, 2), areas | 314.1592653589793, 314.1592653589794, 789.5683520871487 | 100π, 100π, 80π² |
| Radius of circles 1/3, 0.1, 123.456789 | **0.3333333432674408, 0.10000000149011612, 123.456787109375** | exact |
| Radius of a line, an ellipse, a B-spline | **0**, valid | refused |
| Radius of a hole's wall (`MeasureRadius`; `Measurement`) | "Cannot calculate radius"; 3 | 3 |
| Position of a vertex; of an edge | the point; "Cannot calculate position" | the point; refused |
| Centre of mass of a box; a face; an edge | (5,5,5); (0,5,5); (5,0,0) | the same |
| Centre of mass of a vertex; of a compound of two boxes | **(0,0,0)**, valid | refused; (15, 5, 5) |
| The common of two tori (2, 1) 2.2 apart (a compound of one solid), volume and centre (`Measurement`) | 12.358402952815341; (1.099992541373971, −1.08e-5, −8.76e-6) | centre (1.1, 0, 0) by symmetry |
| The same common's centre by `MeasureCOM`: the whole object; its `Solid1` | **(0,0,0)**, valid; (1.099992541373971, −1.08e-5, −8.76e-6) | (1.1, 0, 0) |

## Bug fixes from FreeCAD's history

| Commit | What it fixed | In Silico |
|---|---|---|
| `aeeb62d204` (2022-11) | `Measurement::angle` of two lines returned the supplement depending on which way the lines ran; now the smaller of the two. | An angle never depends on which way an edge runs or a face is oriented. |
| `92819be7fd` (2022-10) | Added the three-point angle, reading the third point from the second reference's object, a bug still on main (observed: an exception). | Not ported: M4.5 has no three-point angle. If one comes, each vertex by its own name. |
| `075cbb64f0` (2022-11), `0be29b11b7` (2024-09), `49a38defe0` (2026-07), `383d14533d` (2026-08) | Elements measured without their global placement, then with placements applied twice or lost inside containers and links. | Silico measures each feature's solid where the timeline built it; there are no containers or links. Tests measure after a translate. |
| `54c278c123` (2024-09, #16794), `69676a0f9d` (#16820), `1acafb240a` (2025-02, #19452, #19349) | Segfaults from mixed known and unknown selections and from null shapes. | Every name is resolved before a request reaches the worker, and the worker checks every element it's sent. |
| `2b2a82d901` (2025-01) | A crash measuring the length of an infinite edge (a datum line). | Silico's B-reps hold no infinite geometry (refused when read, M1.9). |
| `62a44a94f6` (2024-09, #16183) | A crash when a measured element was removed; and `MeasureArea` and `MeasureLength` skipped an element they couldn't measure, summing the rest. Now they fail. | A name that finds nothing is `reference_broken` with candidates (M2.8); nothing is skipped. |
| `7e6775d2c0` (2025-06, #22016) | A segfault measuring a position with no element. | The request's schema requires its elements. |
| `14ec1e6603` (2024-07, #15349) | A leaked copy of every measured shape. | Not applicable. |
| `04a6f38ec8` (2024-10, forum t=91570) | Two circles measured their least distance; now their centres. | Decision 1. |
| `0c4e125e44` (2025-08, #23385) | QuickMeasure: centre and axis distances for holes, and a vertex-to-cylinder distance that wasn't computed. | As above. |
| `de14265ba7` (2025-08, #22878) | A B-spline or Bézier edge with two poles, straight, couldn't be used for an angle. | A two-pole B-spline or Bézier edge is straight exactly, so it's a line for angles. |
| `171389d9d3`, `a431ccc156` (2025-10) | Ellipse, hyperbola, and parabola edges couldn't be measured for length. | Any edge has a length. |
| `75236d4b13`, `c9b87c5862` (2025) | Area only for planes and cylinders. | Any face has an area. |
| `1818911c5f` (2026-02, #27254; backported, in 1.1.3) | The angle depended on edge and face orientation; now flipped about the midpoint of the elements' centres. | Its results are the defects above; not ported. |
| `165c08f9ff` (2026-06, #24514), `a7ad0ebbc1` (2026-07), main | Main's new angle failed for parallel faces, and divided by zero for a line along a face's normal (now 0 or 180). | A line along a plane's normal is at 90° to it. |
| `a48d5e2a15` (2026-09, #31905), main | Cylinder and cone axes in angles, folded to the acute angle. | Later: M4.5 has lines and planes. |
| `917aad2c5d` (2026-04, #29235), `1b280a4d18` (2026-04, #29369), main | The tool wouldn't measure distance to spheres, cones, tori, and B-spline faces, though its computation handles them. | Following main, not 1.1.3, is decision 5. |
| `5e482a8310` (#24853), `356fe85d01` (#27044), `f153960396` (#27415), `cb32435d74` (#30331), main | A diameter measure; radius and diameter of cylinder faces and discs; a division by zero placing the radius label; the radius kept as a double. | Exact radius and diameter of circles and cylinders. 1.1.3's float radius isn't ported. |
| `b9155035fe` (2026-05; backported as `07c7628a88`, in 1.1.3) | Lengths and areas held as `float` in Part's handlers. 1.1.3's `getLength` and `getFaceArea` return double; only `getRadius` is still `float`. | Every measure is a double. |
| `a2f331e0d2` (2024-06) | `MeasureLength` failed on closed circles: it took the edge's direction from its first vertex to its last, a zero vector. | A closed edge has a length; a length never depends on an edge's ends. |
| `130d5618c2` (2025-05) | Angles from planar faces whose surface isn't a plane (a planar B-spline, found planar by `GeomLib_IsPlanarSurface` within a tolerance), through `VectorAdapter`. | Not ported (decision 5): planarity found within a tolerance is a heuristic. |
| `79738eec38` (2025-07) | `Measurement::getShape` took a hint so that a sub-element inside a compound could be found; the hint is ignored since `1acafb240a`. | Silico's elements are named in one solid per step; no compounds. |
| `8234df1647` (2026-08), main | QuickMeasure's distance between two discs regressed when discs became their own type (`03488e2cb6`); fixed, with an axis distance, and `QuickMeasure.cpp`'s tests added. | Planar faces are planes whatever their outline. |
| `aedd7645b1` (2026-03), main | A mass-properties object (volume, mass, centre, inertia). | M4.5's mass properties are M1's (decision 4). |

## Silico today

M1 measures a solid two ways (`crates/silico-kernel/cpp/bridge.cpp`):

- `measure`: volume, area, and centre of mass integrated adaptively to a relative 1e-9 (`silico_protocol::MEASURE_PRECISION`), with the face, edge, and vertex counts and the tight bounding box. It's what `Op::Summarize` returns and what fingerprints hold (volume, area, `center`, box, counts; `document::Fingerprint`). It integrates the shape moved by minus its tight box's centre, and moves the centre of mass back (2026-10-25): OCCT evaluates every surface where the shape is, so a shape far from the origin lost the low digits of its own size there (a 1 nm × 1000 × 1000 foil at x = 1e5, a box moved there by its location, measured 0.999998 mm³ for 1); moving it back composes the two moves first. A `GProp_GProps` built about the centre wouldn't do: `VolumeProperties` replaces the one it's given with one about the shape's location. Pinned by `a_nanometre_foil_far_out_measures_its_one_cubic_millimetre` and `a_boxs_volume_and_area_are_its_sides_products_to_a_relative_1e9` (crates/silico-kernel/tests/adversarial_mass_properties.rs). `measure_as_freecad` integrates the shape where it is, as FreeCAD does.
- `measure_as_freecad`: the same with OCCT's default integration, the calls `Shape.Volume`, `Shape.Area`, and `Shape.CenterOfMass` make, for comparing with the oracle like for like (`Op::MeasureAsFreecad`).

The Measure module's volume, area, and centre of mass are `BRepGProp` with default integration (`Measurement::volume`, `area`, `massCenter`, `MeasureArea`, `MeasureCOM`), so they are `measure_as_freecad`'s numbers: the same calls on the same OCCT. Default integration is up to 1% off on faces trimmed by curves (docs/ports/booleans.md), and its centre of mass for the tori above is 1e-5 off. M4.4's `describe` (each element's area, length, position, axis, and radius) is the other measure M4.5 builds on.

M4.5's least distance is `Op::Distance` (`silico_kernel::distance`, `KernelRequest::distance`): two elements, each a face, edge, or vertex by its number, of one shape or two, given to OCCT's `BRepExtrema_DistShapeShape` on one thread at its default precision, as FreeCAD's Measure runs it. The worker sends the distance, how many pairs of points OCCT found it met at, and one of them, the witness, chosen by coordinates (`silico_protocol::witness`: the pair whose two points, as an unordered pair, come first by (x, y, z), by `f64::total_cmp`), so it's the same pair whatever order OCCT finds them in. OCCT's search isn't symmetric in its two shapes (given them the other way round, it can find other pairs: two faces of NIST's CTC 01 gave witnesses 47 mm apart, and two conics distances an ulp apart), so the bridge always gives it the two elements in one order, by their own B-reps (each with its place), and puts its pairs back in the request's order: swapping the elements swaps the witness's points and nothing else, and nothing but the two elements decides it. The witness is chosen among the pairs within OCCT's precision (1e-7) of its distance: its filter means to keep only those, but skips the pair after each it drops. Refused, as data: a solid or an element numbered 0 (`InvalidParameter`, by `silico_protocol::check_distance`, which the core and the fake refuse by too), or an element its shape hasn't (`ElementMissing`, its number and its shape's count as data), each naming `first` or `second`; OCCT finding no distance (`DistanceNotDone`, kernel_failed, its cause `BRepExtrema_DistShapeShape: not done`), and a value that isn't finite (`NotFinite`); the core checks the reply again (finite, not negative, at least one pair) before it's had. It doesn't hold the witness's length to the distance: the two are OCCT's, within its own precision of each other, and a check at any tolerance could refuse a real reply. The core's `distance` and `angle` commands (`command::measure`; docs/design/m4.5-measure.md) build on it: names found as M2.8 finds a reference, `center_distance` and `normal_distance` from the descriptions, and the angles in the core. `distance`'s `center_to_element` adds `Op::PointDistance` (`silico_kernel::point_distance`, `KernelRequest::point_distance`): a point (a centre) and an element, the point made a vertex with `BRepBuilderAPI_MakeVertex` and given to `BRepExtrema_DistShapeShape` first, on one thread at its default precision, as FreeCAD's `circleCenterDistance` does; its reply `Distance`, `from` the point, its witness chosen as above; refused, as data, for a solid or an element numbered 0, or a point that isn't finite or is past 1e12 mm of the origin (`check_point_distance`), and for an element its shape hasn't (`ElementMissing`), each naming `element` or `point`.

**Beside some faces `distance` can answer too far, as FreeCAD does** (found by `/break-it`, 2026-12-24; #825). First accepted as FreeCAD's; since 2026-12-25 it's to be put right for straight and round edges, and the rest said in the answer, in a change of its own (Fable, the maintainer's veto open). For a straight edge OCCT works the nearest place out by formula only beside a cylinder, a sphere, or a plane along it. A plane that leans on the edge comes steadily nearer along it, so what's nearest is an end of the edge, an edge of the face, or where the two cross. Beside any other surface it seeks one place with a swarm of particles and refines that; where that fails it has only the edge's ends and the face's own edges left, and answers from those. Of 3,024 edges 20 mm off a barrel 80 across its middle, whose side is an arc whose circle reaches the axis, so that OCCT keeps it as a `SurfaceOfRevolution`, 169 read more than 20, by up to 0.12235: OCCT gave the way from one end, √(50² + 3.5²) − 30. FreeCAD 1.1.3 gives the same 169 and the same most. The same barrel started elsewhere round its axis was right to 1e-7 on every one. Beside a cone it's commoner, and more: of 780 edges along an axis, beside cones at random, 13 read too far, by up to 0.398779. A screw's axis beside a drilled hole's point, two holes in one plate, is the ordinary case: on OCCT 7.8.1, which FreeCAD 1.1.3's own macOS app carries, 25 of 152 at random beside a ⌀6.8 hole's point read too far, by up to 0.20, and 42 of 109 beside a ⌀20 hole's, by up to 1.84; and one that's 8.571673 from its point reads 10 there, and on 7.9.3 at 17 of 24 turns of the point about its own axis, right at 3. Beside a torus it misses too: of 842 edges at random in a ring, 12 read too far from its face on 7.9.3, by up to 1.3491. It never answers short, since its answer is always between two real points.

How often, at random, on OCCT 7.9.3 as Silico builds it (2026-12-25). A pair counts as too far where some point of the one is nearer the other than the answer by more than 1e-5, by OCCT's distance from a point: so each is shown, and between two faces, where only the best two places of a grid are followed, there may be more.

| Between | Pairs | Too far | By up to |
|---|---|---|---|
| A straight edge and a drilled hole's point | 6,806 | 808 | 2.565 |
| A hole's rim and a drilled hole's point | 6,644 | 941 | 0.238 |
| A hole's wall and a drilled hole's point | 6,644 | 14 | 0.0007 |
| A straight edge and any cone's face | 1,375 | 20 | 3.147 |
| A circle, and an arc, and a cone's | 1,365, 1,392 | 62, 28 | 1.620, 1.146 |
| A straight edge, and a circle, and a barrel's side | 1,291, 1,299 | 4, 1 | 0.708, 0.398 |
| Two cones' faces | 152 | 12 | 0.645 |
| A cylinder's face and a cone's | 144 | 5 | 0.724 |
| A cone's face and a spline's; a plane's; a barrel's | 151, 152, 144 | 1, 1, 1 | 1.307, 0.303, 0.093 |
| Two tori's faces | 132 | 1 | 0.164 |
| A straight edge, a circle, or an arc, and a plane, a cylinder, a sphere, a torus, or a spline's face; an arc and a barrel's side | 21,706 | 0 (a torus missed in 12 of 842 through its ring, above) | |
| Two faces, of the other 21 pairings of these kinds (two splines' weren't asked) | 3,050 | 0 | |

`Op::NearestFaces` (`silico_kernel::nearest_faces`, `KernelRequest::nearest_faces`; docs/design/bolted-joints.md, sections 4.3 and 5) gives the nearest face to each of a list of lines: how far a bolted joint's plates reach about their screws. A plate read wider than it is passes a joint that may not hold, so here too far isn't accepted. Beside a plane, a cylinder, or a sphere it makes `distance`'s call (of 12,600 lines at random beside a plane, 7,720 beside a cylinder, and 480 beside a sphere, each was right to 0.0001), the line going through no face, as a hole's axis goes through none of its plate's. Any other face is measured from points of the line instead (`crates/silico-kernel/src/nearest.rs`):

- *Why that settles it.* The square of the way from a point s along the line to one point of the face is s² plus something linear in s. The least over all the face's points, less s², is then the least of many straight lines, and between two places it is never under the chord. So the face's distances d₁ and d₂ from two points w apart bound how near it can be to any point u past the first: d² ≥ d₁² + (d₂² − d₁²)u/w − u(w − u). The line is cut where that bound is least until none is more than 0.001 mm (`NEAREST_WITHIN`) under the nearest found, or all are past another face's distance.
- *What's given* is the bound, never the nearest found: up to 0.001 mm short of what it is, and never over. Of 1,560 lines at random beside cones, 480 beside tori, and 240 beside B-splines, none read over, and the shortest by 0.000993.
- *Which face is named* is the nearest to the nanometre, and of those as near the first by number, elementary or not. Two sides that aren't alike, and within 0.001 mm of as near, are told apart by what's settled of each: either is right to that, and it's the same one on every machine.
- *What it rests on:* OCCT's distance from a point to a face, which agreed with each face's mesh to the mesh's own 0.02 mm.
- *How much it takes.* One request measures from 50,000 points at most, and past that is refused (`NearestNotSettled`), naming the face and the line, since a distance that isn't settled isn't given. A point takes 0.012 to 0.11 ms beside a cone, 0.07 to 0.34 beside a torus, and 0.48 to 0.50 beside a B-spline, so the bound is 0.6 to 25 s on the build machine, under the worker's 60.

| A request (release, one core of the build machine) | Points | Time |
|---|---|---|
| A line from each of 100 holes in a plate 12 thick, plain | 0 | 13.4 ms |
| Their mouths rounded | 512 | 19.9 ms |
| Countersunk | 512 | 19.5 ms |
| 40 thick, a drilled point between each four | 972 | 27.3 ms |
| From each of 1,000 countersunk holes, 12 thick | 6,992 | 320 ms |
| The same, 40 thick | 10,488 | 349 ms |

  The last is the ordinary part that comes nearest the bound, at a fifth of it. What takes most is a face that lies close beside a line all along it, as many points as the line is long over 2√(2 × 0.001 × how far it is): one line, a metre long and 2 mm off, takes 8,193.

The other distances a joint asks for were checked and need no guard: from a point to a curved edge (11,880 pairs, each agreeing with the mesh to its deflection), and between a tapped hole's rim and the edge of a hole across it (400, right to 5e-8 against r and depth by hand).

## Known wrong results

OCCT's precise integration, `BRepGProp::VolumeProperties` and `SurfaceProperties` to a relative 1e-9 (`measure`), is right to what the gate measured on every face Silico's own features make that Silico has a value by hand for: volumes to 7.5e-11 or better, areas to 1.2e-9 or better (patch 0004's gate, 2026-10-25: the hand-value tests in crates/silico-kernel/tests/extruded_bsplines.rs, revolution_measures.rs, adversarial_revolution_measures.rs, and adversarial_measure_refine_u.rs, every one through a kernel worker on Silico's deterministic build). What it still gets wrong is listed below, each reached only by imported parts, and one by a boolean's trim at the asked precision: along the edges (L), a meridian of many spans and a rough face trimmed across many knots; faces of 1953 or more U spans (a span dropped at the cap); integrands kinked inside one U span; and compounds whose parts are far from the box's centre. Its default integration (FreeCAD's `Shape.Volume` and `Area`), which `measure_as_freecad`, the oracle, and the stress reference use, is untouched by Silico's patches, to the bit, and stays wrong where it was: by 4.4e-5 on the extruded fixture, 6.7e-6 on the revolved cap, up to 1% on faces trimmed by curves (docs/ports/booleans.md). Silico accepts that, as FreeCAD does, and keeps the precise value, the maintainer's choice of accuracy over FreeCAD's parity (2026-10-09).

**What was wrong, and the two patches that fixed it (2026-10-25).** OCCT 7.9.3's precise path (`BRepGProp_Gauss::Compute` with an `Eps`) integrates a face bounded by edges along each edge's pcurve (L), refined adaptively, and at each L point across the surface's U, over the spans `BRepGProp_Face::UKnots` gives: a `GeomAbs_BSplineSurface`'s knot spans, thirds of 2π for a cylinder, cone, sphere, or torus, and one span for anything else. It never refined U: its loop subdivides only while `EpsU` is set, and `EpsU` was set only in a branch that loop can't reach (`BRepGProp_Gauss.cxx`, lines 568, 757, and 870 in 7.9.3; the same in 8.0.1); and U's error never reached the estimate (stored only on the first L order's pass, line 885, and cleared at every L point, line 715). So whatever varies along U was integrated by one fixed Gauss rule per span, and OCCT estimated about 1e-16 throughout. Silico's own revolve reached it, so did imports:

| Shape | By hand | Was (precise, 7.9.3) | Now |
|---|---|---|---|
| A barrel (an arc whose circle reaches the axis, a `SurfaceOfRevolution`) revolved a whole turn | Pappus, 526.33431398915138 | 2.2e-7 low, its centre 9.3e-4 off the axis | patch 0003: 6.5e-16 |
| The fixture's cubic cap revolved a whole turn | 14789π/420 = 110.62146131890346 | 3.9e-6 low, its centre 0.033 off | patch 0003: 1.2e-15 |
| The horn torus primitive (a `SurfaceOfRevolution`): its centre | the origin | 7.46e-6 off | patch 0003: 1e-11 of its radius |
| A surface of revolution whose U starts past 4π/3 (an import) | the barrel's | up to 2.2e-7 low (0003 left it) | patch 0004: 2.1e-15 |
| That cap extruded 2 (`extruded_bspline.brep`): its volume | 3.8 | 3.7964232643296967, 9.4e-4 low | patch 0004: exactly 3.8 |
| Its extruded face's area | 2 × 4.404055873552449 = 8.8081117471048974 | 8.83202504977072, 0.27% over | patch 0004: 2.8e-13 |
| A four-span cubic extruded 2: its volume, its extruded face's area | 25.234316036331883 (Green's theorem), its length × 2 = 19.869012098272371 | 1.4% high, 3.9% over | patch 0004: 7.5e-11, 3.5e-10 (slanted: 1.14e-9, to the asked precision in both directions: U's and L's 0.9 × 1e-9 can add, so 2e-9 is the bound) |
| A one-span cubic extruded 2: its extruded face's area | 12.78195215476539 | 7.4e-5 over | patch 0004: 9.6e-15 |
| The stress test's five valid prisms of one-span B-splines, slanted: their areas | the caps by Green's theorem, the sides by Gauss–Legendre on FreeCAD's evaluation of the curve | 3.0e-4 to 5.2% off (case 128: 138.616 for 146.208) | patch 0004: 2e-11 or better |
| B-spline surfaces (a cubic ruled to its copy 2 above): one span, four spans | 2 × the length | 5.9e-6 over, 1.3e-5 short | patch 0004: 5.5e-14, 3.3e-13 |
| The ruled B-spline face of `curves_and_surfaces.brep` | 6.536576479347287 | 3.2e-7 short | patch 0004: 2.6e-13 |
| A rough 400-span B-spline face trimmed to the triangle under its diagonal (narrow U strips after wide ones; an import) | 0.590013413208074, exact along V to v = u, Gauss–Legendre along U split at every knot | 4.8e-9 over | patch 0004: 1.26e-9 for this draw, as it happens (other draws are about 1e-5 off, L's residual along the diagonal, below; before the bounded search, 6.4e-6 low) |
| NIST's `ctc_02_asme1_ap203`: its volume | two knot-split integrations, 47101340.758 and 47101343.072 | 47103045.68, 3.6e-5 high | patch 0004: 47101342.98 |
| A B-spline face of 1953 or more U spans (an import): its area, a planar 2000-span square | 1 | 1 − 1/2000: the first pass zeroes the span at the subdivision cap's index (`JU == UMaxSubs` while `kUEnd == 1`), span 1953, in U and along L alike | unchanged by patch 0004 (no U tolerance past the cap: integrated as before, to the bit); pinned as right or this (`a_planar_bspline_face_of_two_thousand_u_spans_measures_its_area`, `a_prism_of_a_two_thousand_span_bspline_face_is_a_unit_cube`: 1 − 1/6000 and 5.999) |
| A rough B-spline face of 1952 or more U spans (cubic, its poles jumping by about a span's width; an import): its area | Gauss–Legendre on Cox–de Boor, V exact: 2000 spans 2.8315774454792653 (2.8292641882719094 without span 1953), 1952 spans 2.735485100972233 | U never refined: 2000 spans 3.74e-6 off besides span 1953, 1952 spans 3.85e-6, estimating 1.7e-12 | patch 0004: 2000 spans the same bits (no U tolerance past the cap), and 1953 spans, the cap's own count, 3.86e-6 besides its span 1953; 1952 spans 3.89e-6 (its first refinement step reaches the cap, whose branch keeps the first pass and loosens L); 200 spans, under the cap, 4.6e-12 (2.0e-11 before; held to 1e-11). Pinned at 4e-6 (`a_rough_bspline_face_of_two_thousand_spans_past_the_cap_measures_in_time`, `a_rough_bspline_face_of_exactly_the_caps_spans_measures_as_past_it`, `a_rough_bspline_face_of_1952_spans_reaches_the_cap_on_its_first_refinement`) |

Patch 0003 gives a `SurfaceOfRevolution` a torus's three U spans; patch 0004 refines U until its two Gauss orders agree to the asked 1e-9 of each strip's magnitude (the integral of the absolute values of the volume element's terms, (|x xn| + |y yn| + |z zn|) / 3, over the strip's first pass, and for an area the strip itself), as L is refined, so a strip whose terms cancel (a face through the vertex mean the volume is integrated about) stops after its first pass instead of refining to its cap at every L point (a 60 × 60-span planar B-spline face 0.25 s, not 59 s), and a face whose initial spans already reach the cap (1953) isn't refined along U at all, as before the patch; so an integrand that's only piecewise smooth inside one U span (an extrusion across its curve's knots) is integrated to about that, not to round-off (7.5e-11 on the four-span cubic's volume). Where a strip's terms cancel, U's allowed error, 0.9 × 1e-9 of the magnitude, is more than of the strip: summed over a shape, 1e-9 of the integral of the terms' absolute values, which is the volume times about 1 to 3 for convex parts about their vertex mean and 10 to 100 for thin walls and re-entrant ones, the same ratio L's tolerance has always had (relative to each face's own value); measured against a tolerance relative to the strip, 2.4e-15 on NIST and round-off on every hand case. The interval U splits, and U's error, are the largest of the current strip's own intervals: OCCT clears its error vector only to each strip's own cap (32 × its spans + 1), so a search of the whole vector, as the amended patch first had it, found a wider earlier strip's stale errors past it and split intervals the strip doesn't have (a rough 400-span face trimmed to a triangle measured 6.4e-6 low, one of 1000 spans ran past the worker's 60 s, and NIST's `ctc_02_asme1_ap203` split such an interval 152 times). Searching the strip's own intervals is bit-identical to clearing the whole vector for each strip, as OCCT's master does. Patch 0004 costs 0.85 times main's measure on NIST's 32 readable parts (16.2 s to 13.9 s, the least of three runs each; 5.4 s on `ctc_02_asme1_ap203`, 1.4 s before, whose U reaches the subdivision cap, against the worker's 60 s), and 0.55 times on the determinism sweep's 208 shapes (0.92 s to 0.51 s): where U is right, L's two orders agree sooner, on the half tori most (0.044 s to 0.0055 s each). A document saved before patch 0003 with a revolve of such an arc, or a boolean on a horn torus, reports drift on `check` (`silico fmt` re-records it). Under patch 0004 the same is true of a document whose fingerprint holds a B-spline face's area or an extrusion of a multi-span B-spline: a fillet along a curved intersection (a pipe tee's; fillets along lines and circles are cylinders, spheres, and tori, and don't move) and imported parts. No committed fingerprint moved under either patch. `describe`'s face areas and centres of area (M4.4, docs/design/m4.4-describe.md) are this integration's too, so they move with it, as the summaries do. The tests that pinned "right, or OCCT's known wrong answer" (`bsplines_beziers_extrusions_and_revolutions_are_each_their_kind_with_their_poles`, `a_surface_of_revolution_whose_u_starts_off_zero_measures_as_by_hand`) now hold the right answer alone, and adversarial_describe.rs's fixture-volume test, which extruded_bsplines.rs's `the_extruded_fixture_measures_as_by_hand` repeats, is gone.

**Found by `/break-it` on patch 0004, and not its (2026-10-25).** Pre-existing, each the same with the patch removed or no worse:
- *Kinks inside one U span.* An extruded polyline of 200 sides (a degree-1 B-spline, its side one U span to OCCT as every surface of extrusion is): 1.3e-3 high in volume, 7.3e-4 low in area, its centre 2.4e-3 off, estimating about 1e-15; U's cap (33 subdivisions) can't reach 199 kinks, and the cap's branch then sets L's tolerance from U's leftover. Patch 0004 improves it (from 1.9e-2, 18%, and 0.13) and doesn't mend it; of 8 sides, the volume and area are right and the centre 1.9e-3 off (U's error is the mass's alone, `IS_MIN_DIM`). Pinned as right or this (`an_extruded_two_hundred_span_polyline_measures_as_by_hand_up_or_slanted`, `an_extruded_eight_span_polyline_has_its_centre_by_hand`, crates/silico-kernel/tests/adversarial_measure_refine_u.rs).
- *Compounds whose parts are far from the box's centre.* Two 1 nm × 1000 × 1000 foils at x = ±1e5 in one compound: the box's centre is the origin, so the move to it does nothing, and each foil loses its low digits where it is, 1.7e-5 short (1.99998347 mm³ for 2), past a fingerprint's 6 decimals. Pinned as right or this (`two_nanometre_foils_far_apart_in_one_compound_measure_their_two_cubic_millimetres`).
- *Infinite planes accepted.* A plane face infinite both ways, or one way, reads, checks valid, and measures an area of 2e100 (or 0); the gate's `brep_defect` takes infinite surfaces. Silico's features never make one; an import or a cache file could. A refusal at the gate, as the other non-finite refusals, is its own task, and its test (`infinite_plane_faces_are_refused`) goes in with it.
- *L's cap check* is the same `JU == UMaxSubs` shape as U's, reached only if L refines past a 1953-knot pcurve's first pass; no case has reached it (on the faces through the vertex mean `ErrorL` was exactly 0). If one does, it's a crash patch of its own, with its own issue.
- *L's error search*, `ErrL->Max()`, has the stale pattern U's had before patch 0004 searched only the strip's own intervals: `ErrL` is cleared only to each edge's own cap, so an edge after one that refined further could split a stale interval past its own. It's OCCT's, before patch 0004 and untouched by it; no case has shown it. If one does, the fix is the same bounded search, a patch of its own.

Three residuals remain along L, which neither patch changes, and a boolean's wrong result that isn't the measure's:

**Along the edges (L), not U: a surface of revolution of a meridian of many spans (open; found by `/break-it`, 2026-10-25; only an imported part reaches it).** The integration follows a face's meridian along the seam's pcurve, a straight line in (u, v) with no knots, so its L loop starts from one span and subdivides to at most 33 (`BRepGProp_Gauss`'s `MaxSubs`) or until its two Gauss orders agree: a wavy cubic of 17 spans is 6.6e-7 off, of 77 1.3e-5, and of 400 1.3e-3 high, at every angle (1°, 90°, 180°, 360°), so it isn't U's, and neither patch causes or mends it (patch 0004 gives the same values to 1e-14); the cap's own plane face is right (3.4e-14). FreeCAD's default has the 400-span turn 33% low. Sketches make no B-splines. Pinned as right or OCCT's known wrong answer (`a_bspline_meridian_of_many_spans_turned_measures_as_pappus`, crates/silico-kernel/tests/adversarial_revolution_measures.rs).

**Along the edges (L): a rough face trimmed across many knots (open; found by `/break-it`, 2026-10-25; only an imported part reaches it).** A rough cubic B-spline face (its poles jumping by about a span's width) trimmed to the triangle under its diagonal: the diagonal is a straight pcurve with no knots, so L starts from one span and subdivides to at most 33, which can't follow an integrand rough at every one of hundreds of spans. Of 200 spans, 5.2e-7 low; of 1000, 8.7e-6 high (8.6e-6 without patch 0004); of 400, 1.26e-9, as it happens. Pinned at 2e-5 (`a_rough_bspline_face_of_a_thousand_spans_trimmed_to_a_triangle_measures_in_time`, crates/silico-kernel/tests/adversarial_measure_refine_u.rs).

**Along an edge that's no iso-line (open; a boolean's trim).** The barrel about x cut by a box (y > 2 cut away), its side a surface of revolution trimmed by a curve that's no iso-line, is 1.16e-9 low with patch 0003 and with 0004 (1.32e-9 without either): the residual is along that curve, the precise path's own 1e-9 target (`a_barrel_cut_by_a_box_measures_as_by_hand_to_the_asked_precision`, against an independent quadrature, 395.4776670194995).

**A sketch arc across its circle's angle 0, in a boolean (fixed, 2026-10-25; a boolean's wrong result, not the measure's, with or without patch 0003).** Silico built a sketch arc's edge as a whole `Geom_Circle` with the arc's raw angles as its range (`bridge.cpp`'s `make_faces`), negative for an arc starting below the sketch's x axis. A revolve builds its surface on a `Geom_TrimmedCurve` of the edge's curve over that range, and the trimmed curve moves a periodic curve's range into [0, 2π) (`Geom_TrimmedCurve::SetTrim`, `ElCLib::AdjustPeriodic`) and isn't periodic itself, so the revolved face's pcurves lay a turn outside its own surface's V domain. `IntTools_FaceFace` clamped the face's bounds to the surface's, found them inverted, threw, and `BOPAlgo_PaveFiller` recorded the pair as skipped (`BOPAlgo_AlertIntersectionOfPairOfShapesFailed`, a warning): the barrel about z less the box from (−20, 2, −20) to (20, 20, 20) came back whole and "valid" (526.334 for 395.478, and 394.751 for the right 1.5π cut), and `BRepBndLib::AddOptimal`, clamping the same way, gave the tight box from x = −4 for −5. Only a `SurfaceOfRevolution` (a circle reaching the axis off its centre) has the trimmed curve as its basis; cylinders, spheres, and tori were right. Fixed in the bridge: every arc edge is built by `make_arc_edge`, which gives its range OCCT's own adjustment, with `SetTrim`'s precision, as FreeCAD's arcs have (Fable, 2026-10-25). A document saved before the fix with such a barrel reports `drift` on the revolve and every feature built on it until `format` (or `silico fmt`) records it: on the tight box, grown to the right one, for the barrel and a fillet or chamfer of it; and on volume, area, and counts too for a pocket or groove through it, from the uncut barrel's to the cut's. Pinned by the barrel about z cut whole and at 1.5π, its tight box, a loop walking the arc clockwise, arcs from angle 0, −0, and 1e-12 rad below it, and a pad regression (crates/silico-kernel/tests/revolution_measures.rs, against quadrature). Separately, OCCT fails two arcs a different way, FreeCAD's the same, both known wrong results in docs/ports/booleans.md: a barrel of a kilometre's circle (radius 1e6 mm) whose arc turns at most about 6e-6 rad, from any start, isn't cut by a box, warning `BOPAlgo_AlertFaceBuilderUnusedEdges` or nothing (from about 7e-6 rad it's cut right); and a band of arc turning about 1e-6 rad, at any start, isn't cut either, warning nothing. Neither is this fix's: both are from how little the arc turns.

So the measure is right to about the asked precision (1.2e-9 at worst, a revolve trimmed by a boolean) on everything Silico's features make; imports can reach the rest of this section (a meridian of many spans, a rough face trimmed across many knots, 1953 or more U spans, kinks inside one U span, compounds far from their box's centre). The default integration keeps its own errors, which the oracle compares like for like.

**The knot-split check, and why it isn't taken (2026-10-25; Fable for the maintainer, his veto open).** The idea: measure a shape that has B-spline faces again, on a copy with those faces split at every knot (`ShapeUpgrade_ShapeDivideContinuity` to CN), and refuse when the two volumes differ by more than 1e-7. On the 675 valid shapes OCCT made for the stress test and the sweep, it caught the fixture with no false alarm. On real parts it fails:
- **NIST's 31 valid parts:**
  - It flags 12 past 1e-7, from 1.1e-7 to 4.4e-4: `ctc_02`'s and `ctc_04`'s three variants, `ctc_05`'s three, `ftc_07_ap242-e2`, `ftc_10_ap242-e2`, and `stc_10`. Four more sit between 2e-8 and 1e-7. A threshold between 4.4e-4 and the fixture's 9.4e-4 would pass these, but not on any ground: the copies are invalid (below), Gauss–Kronrod sides with today's values, splitting the surfaces only reaches 1.1e-3, and the revolution's error is its angle's, not its knots', so splitting at knots can't catch it.
  - The split copy isn't the same solid: `BRepCheck_Analyzer` finds it invalid on 22 of the 31, every flagged part among them. On `ctc_04_ap203` no face is split at all, yet the volume moves 8.5e-5: the splitter cuts its 224 B-spline edges at their knots and remakes their pcurves.
- **Where Gauss–Kronrod finishes on those parts, today's value is the right one:** it agrees with today to between 2.4e-13 and 3.7e-7, against the copy's 1e-4 on `ctc_02_ap242-e2`. Taking the copy's value would write a wrong volume into a third of real parts' fingerprints. Refusing would fail `check` on them for good, with nothing the document could change, and fail any pad or pocket on them.
- **Splitting the surfaces only** (not the edges and pcurves) still flags 6 of the 11 valid NIST parts with B-spline faces, by up to 1.1e-3, and its copy is invalid on 10 of the 11.
- **It costs** 1.2 to 4.2 times today's measure on NIST.
- **It crashes:** the splitter segfaults on `ftc_08_asme1_ap242-e1-tg`, an invalid part that OCCT's reader accepts (a face with no surface). Silico refuses an invalid solid before measuring it, so that part wouldn't reach the check, but a splitter that segfaults on what OCCT reads would be a `worker_crashed` on every rebuild of any part it can't handle.

So no check is built that refuses or replaces a measure when two integrations disagree. OCCT's own integration is fixed instead (2026-10-25): extrusions by patch 0004, revolutions by patch 0003.

**What was tried, and why it isn't taken (2026-10-24).** Every shape of the determinism sweep (204: the oracle cases, the generated ones, and the sketch features) and every one of `stress.cpp`'s (554) was measured both ways:
- **Gauss–Kronrod** (`VolumePropertiesGK` to 1e-9, its B-spline faces split at their knots; OCCT has no Gauss–Kronrod area) gives the extruded cubic's 3.8. On the 11 of the stress test's 55 B-spline prisms it finished, all invalid, it gives their caps' areas times their heights within 3e-11. But it doesn't finish within 60 s (the sweep's limit) or 30 s (the stress test's):
  - on 3 valid sketch-feature tori (`torus_180_symmetric_*_about_a_line`), at 1e-6 too, with the spans split or not;
  - on all 5 valid B-spline prisms of the stress test, and 2 more of its valid shapes (a compound, and a closed shell that isn't a solid).

  It's also wrong where the precise integration is right. A cylinder of radius 2e-7 (`cylinder_hair`; π × (2e-7)² × 10 = 1.2566370614359172e-12 by hand) measures 1.2566814e-12, 3.5e-5 over, while it estimates 2.3e-10. Where it finishes, it took 1.3 times as long on the stress test's valid shapes (34 s against 26 s), and up to 26 times as long on one shape; on the sweep's, 0.5 s against 0.6 overall, and up to 18 times as long on one.
- **OCCT's own error estimate**, which `VolumeProperties` returns, can't tell a wrong volume either: it's 3.5e-16 for the extruded cubic, 9.4e-4 off. On four valid stress shapes (booleans and meshed booleans) it's 0.7% to 3%, where both integrations agree to 4e-9; on the 5 valid B-spline prisms, 7e-4 to 3e-3, where the volume is right to 3e-15. Refusing a volume on it would refuse right ones.

The stress test's B-spline prisms that the precise integration gets 1% to 7% wrong (cases 139, 403, and 282: 4319.050 for 4624.145, and so on) are invalid. Their B-spline crosses its chord, and Silico refuses an invalid result before measuring it. Its 5 valid ones (cases 62, 128, 337, 381, and 557) it gets right, their caps' areas times their heights (the sweep's z, from their vertices) to 3e-15, while estimating its error at 7e-4 to 3e-3. Of its other valid shapes, the 490 both integrations finished differ by at most 9.4e-8.

## Where Silico differs on purpose

By the project's rules: exact results, structured refusals, determinism, and behaviour after SolidWorks. Five of these choose what a measure means or change M4.5's roadmap row, so they're decisions for the maintainer, each with a recommendation; the rest follow from the rules. What SolidWorks does is taken from its documentation (the SolidWorks 2024 Measure help, `HIDD_MEASURE`; the SolidWorks 2021 eDrawings measure help; CATI's blog on measuring the minimum distance between cylinders), not checked on SolidWorks.

### Decisions for the maintainer

1. **What distance means for circles and cylinders.** FreeCAD measures two circles or arcs centre to centre (`04a6f38ec8`) and everything else by least distance, so crossing circles read 3 where they meet and hole rims 20 where they're 13 apart. SolidWorks' Measure measures arcs, circles, and cylindrical faces (hole walls) centre to centre by default too, with options for the least and greatest distance; FreeCAD 1.1.3 measures two cylinder faces by least distance.
   - (a) Recommended: `distance` is the least distance between any two elements, with its points, as M4.5's row says; for circles, arcs, and cylinder faces the result also carries the distance between their centres or axes as its own field, and for two parallel planar faces the distance between their planes (FreeCAD's `planePlaneDistance`, SolidWorks' normal distance). **This departs from SolidWorks' default**, against "behaviour follows SolidWorks". The reason: SolidWorks' default is which number its dialog shows first, and a person sees the option beside it; an API result has no dialog, and a field whose meaning changes with the kinds of its elements is one an agent misreads silently. Here both numbers are always there, each under one meaning, so an agent asking SolidWorks' question gets SolidWorks' answer by name. The app's measure display (M5) can show the centre distance first for circles and cylinders, as SolidWorks does.
   - (b) Follow SolidWorks: `distance` is centre to centre for circle, arc, and cylinder pairs and least otherwise, with the least distance as a field. M4.5's row then changes ("the least" becomes "SolidWorks' default distance").
   
   Either way, M4.5's oracle cases for circle pairs compare the centre distance with FreeCAD's `Distance`, and the least distance with `distToShape`.
2. **What an angle means.** 1.1.3 reports 150 for a 30° wedge, 120 for a line 30° off a plane, 90 for an L-block's inside corner, and 60 or 120 for crossing segments by which way one runs; its values depend on where the elements' centres are. Main reports 30 for the wedge and the line, 0 for a line along a plane's normal, and 90 for the inside corner (by its code); QuickMeasure folds lines to 0 to 90. What SolidWorks reports for two planar faces, a face and a line, and a reflex edge is **unknown here, to be checked on SolidWorks** before this is decided. M4.9's bracket has a reflex corner: the inside of its L, 270° through the material and 90° between its planes.
   - (a) One angle, between the elements' lines and planes, 0 to 90: a 30° wedge 30, a chamfer meeting its top at 135° through the material 45, the L's inside corner 90, lines at 120° 60 whether or not they share a vertex, a line 30° off a plane 30, a line along a plane's normal 90. It depends on nothing but the two lines or planes, so it never jumps with topology or position, but it can't say 135 or 270.
   - (b) Recommended: (a), plus a second field where the elements meet: two planar faces that share an edge also give the dihedral angle through the material, 0 to 360 (30 for the wedge, 135 for the chamfer, 270 for the L's inside corner); two straight edges that share a vertex also give the angle between them at that vertex, 0 to 180 (120). The first field never jumps; the second is there only while the elements meet, so a fillet between the chamfer and the top, or a gap between the lines, removes it rather than changing a number.
   - (c) One angle whose convention follows topology: through the material where faces share an edge, at the vertex where edges share one, else 0 to 90. It **jumps with topology**: the chamfer and the top read 135 sharing an edge and 45 once a fillet separates them, and lines read 120 from a common vertex and 60 with a gap. The reflex corner reads 270.
   
   Whichever is chosen: computed as `atan2(|a × b|, a · b)`, exact near 0 and 180, never `acos`; never dependent on which way an edge runs or a face is oriented; M4.5's analytic wedge test is 30 under all three. M4.5's oracle cases compare the folded angle, min(a, 180 − a), where Silico's convention differs from FreeCAD's, and say so.
3. **Where the least distance is met more than once.** FreeCAD reports BRepExtrema's first solution, OCCT's traversal order. Breaking the tie by position (the pair whose first point is least by (x, y, z)) picks among ties, against M4.4's decision 4 (a query never picks among ties; it returns every tied result and says so). Recommended: the result carries every pair BRepExtrema gives at the least distance, ordered by their points' coordinates so the list is deterministic (an order, not a choice), and says how many there are. Two cautions. BRepExtrema's solutions are equal only within its precision (about 1e-7), and elements that share vertices or edges can give duplicate pairs (found in review; not reproduced in this note's cases), so pairs within that precision of each other are merged as one: the one tolerance, OCCT's own. And the pairs are what BRepExtrema finds (the corners of two parallel faces, the ends of two parallel edges), not the whole set where the least is met: the result says the distance is met along an edge or over a face only as "more than one pair". M4.5's row ("the points where it's met") needs "every tied pair, as M4.4's ties" added.
4. **Mass properties precise, not as FreeCAD integrates them.** M4.5's row says "as M1 measures them as FreeCAD does", which is `measure_as_freecad`, OCCT's default integration. Recommended, amending the row: volume, area, and centre of mass from M1's `measure` (a relative 1e-9), volume and area the numbers the feature's fingerprint holds, so a measure never disagrees with the document, and the centre to the nanometre; compared with FreeCAD through `measure_as_freecad` at the oracle's tolerance. The reason: default integration is up to 1% off on faces trimmed by curves (docs/ports/booleans.md) and its centre for the tori above is 1e-5 off, and "exactness over heuristics" asks for the precise number when it costs one request.
5. **Which pairs, 1.1.3's tool or main's.** M4.5's tests say a measure FreeCAD 1.1.3 refuses for a pair of kinds is refused. 1.1.3's gate refuses distance to sphere, cone, torus, and B-spline faces, which its computation measures correctly (a sphere's face 15, a cone's 15, observed) and main's tool accepts (`917aad2c5d`, `1b280a4d18`). 1.1.3's gate also accepts, for angles, a planar face whose surface isn't a plane (`130d5618c2`), found planar by `GeomLib_IsPlanarSurface` within a tolerance. Recommended: accept distance to any face, following main, and refuse an angle with a face whose surface isn't a plane, following "exactness over heuristics"; M4.5's row then reads "a measure FreeCAD 1.1.3 refuses for a pair of kinds is refused, except distance to curved faces, which main measures; and an angle with a planar face whose surface isn't a plane is refused, which 1.1.3 accepts". The alternative is 1.1.3's gate exactly: distance to those faces refused too.

### Following from the rules

- **Refusals name both elements, never NaN or 0.** Every pair or element a measure doesn't take is refused with a structured error naming each element by its stable name with its kind and geometry type, the measure, why ("an angle needs straight edges and planar faces; `…Edge3` is a circle"), and which measures do apply. That covers FreeCAD's NaN angles, its radius of 0 for a line, its centre of mass that's never set, and its unchanged values after "Could not get shape". Refused, as 1.1.3's gate refuses them (with decision 5's two changes): a distance with a solid; an angle with a vertex, a curved edge (circle, arc, ellipse, a B-spline or Bézier that isn't two-pole), a curved face, a face whose surface isn't a plane, or a solid; a radius or diameter of anything but a circle or arc edge or a cylinder face, whole or a section (M4.5's scope: sphere and torus radii come with `describe`, and a torus has two); a length of anything but an edge; an area of anything but a face (1.1.3's `MeasureArea` takes a shell or a solid too, its whole surface, 599.9999999999999 for a 10 mm box; Silico gives a solid's area with its mass properties instead, so the area measure keeps to one meaning); a position of anything but a vertex. A name that finds nothing is `reference_broken` with candidates (M2.8).
- **Distances between elements, not whole solids, in M4.5.** 1.1.3's gate refuses solids for distance, and its computation measures a point inside a solid as 0 from it. Between two features' solids comes later, with that 0 decided then.
- **BRepExtrema on one thread,** as in FreeCAD, so its solutions come the same way every run.
- **Lengths integrated precisely.** FreeCAD's Measure lengths use default integration (0.13% long on an ellipse). Silico measures a line from its ends, a circle or arc as radius times angle, and other curves with `GCPnts_AbscissaPoint::Length` to a relative 1e-9 (`MEASURE_PRECISION`, as volumes). The oracle comparison takes FreeCAD's `Edge.Length`, which agrees, not `MeasureLength`.
- **Radius and diameter exact.** From the geometry, as doubles (1.1.3 rounds `MeasureRadius` to float); diameter is twice the radius, exactly.
- **One computation per number.** A face's area, an edge's length, a vertex's position, and a circle's radius from M4.5 are `describe`'s numbers (M4.4), so a measure and the element list never disagree.
- **Signed components.** FreeCAD's `DistanceX`, `Y`, `Z` are absolute values. Silico returns the points; their difference is signed and exact.
- **No document objects or GUI.** FreeCAD's measures are document objects that recompute when their links change, with view providers, labels, and units chosen for display. Silico's are commands of the core's API (M4.1), each returning a value; nothing is stored in the document. Results are in millimetres and degrees, as the document's numbers are.
- **Finite results only.** The worker returns raw measures, checked finite before they leave it (as `check_freecad_finite` does for M1's), and the core decides; a degenerate case (a zero-length chord, a direction that isn't one) is a refusal, never a value.

### Decided (Fable, 2026-10-23; the maintainer's veto open)

Decisions 1 to 5 are decided. For 1 to 3 and 5's distance, the full record, with its reasons, the build, every test, and the residual risks, is `~/.cache/silico-review/m4-measure-fable.md` on the maintainer's machine. What M4.5's design takes from it:

- **Two commands, `distance` and `angle`**, each taking exactly two elements by stable name (`{"elements": [a, b], "feature": id | null}`) and returning one fixed shape, every field always present and `null` where it doesn't apply. Lengths are `Length`, angles `Angle`, points `[Length; 3]` in global coordinates.
- **`distance`** returns `{distance, from, to, center_distance, normal_distance}`, and, since the maintainer's addition of 2026-10-25, `center_to_element` (below, in *Departures found in M4.5's review*).
  - `distance` is always the least distance between the elements as bounded, for any pair (curved faces included, following main).
  - `from` and `to` are one pair where it's met: among the kernel's solutions, the one whose two points, as an unordered pair, come first by (x, y, z). A witness, not an identity, so this isn't a tie broken among results (decision 3's recommendation, every tied pair, is not taken).
  - `center_distance` is present when both elements are a vertex, circle, arc, or cylinder face (its axis as an infinite line): rims r3 and r4 with centres 20 apart read 13 and 20.
  - `normal_distance` is present when both are straight edges or planar faces whose `angle` reads exactly 0 or 180: the perpendicular distance from the second's reference point (a face's centre of area, an edge's midpoint) to the first's carrier; for an edge and a face, the edge's midpoint's from the face's plane, whichever comes first (a correction of the rule's wording, from M4.5's `/break-it`: taken literally, it measured a face's centre from an edge's line, so an edge lying in a face read 0 one way and 5 the other).
- **`angle`** returns `{angle, vertex}`, computed in the core with `libm`'s `atan2`, never `acos`.
  - Two planar faces: `atan2(|n1 × n2|, −n1 · n2)` over their outward normals, 0 to 180, the angle of the wedge both normals point into, the same whether or not they share an edge (so a fillet can't change it). A 30° wedge reads 30, a 45° chamfer against the top 135, parallel faces 0 or 180, never refused. Not the recommendation above: "dihedral when sharing an edge, else 0 to 90" would turn 150 into 30 when a fillet is added.
  - Two straight edges sharing exactly one B-rep vertex: the angle at it, 0 to 180, with `vertex` naming it. Other straight edges: 0 to 90 between their lines.
  - A straight edge and a planar face: 0 to 90.
  - Anything else (a vertex, a curved edge, a curved face) is refused, naming the element, its kind and type, and what applies to it.
- **To check on SolidWorks:** whether two faces of a 30° wedge read 30 or 150. If 150, the face formula flips; the shape stays.
- **Mass properties (decision 4), decided by the maintainer's standing choice** of accuracy over FreeCAD's parity in measurement (2026-10-09: summaries integrate adaptively although FreeCAD uses OCCT's default): volume, area, and centre of mass come from M1's `measure` (a relative 1e-9), the numbers a feature's fingerprint holds, and are compared with FreeCAD 1.1.3 through `measure_as_freecad` at the oracle's tolerance. M4.5's row reads "Mass properties of a solid (volume, area, center of mass, as M1's `measure` gives them, precise to a relative 1e-9; compared with FreeCAD through `measure_as_freecad`)" in place of "as M1 measures them as FreeCAD does".
- **A face whose surface isn't a plane (decision 5's second half), decided by the recommended default, the maintainer's veto open:** an angle with it is refused, though 1.1.3 takes a face `GeomLib_IsPlanarSurface` finds planar within a tolerance (`130d5618c2`): that's a heuristic, and only a `Geom_Plane` is planar, as only an edge `describe` classifies as straight is straight. The refusal's suggestion names the face's own surface type (a B-spline surface, say). M4.5's tests read "a measure FreeCAD 1.1.3 refuses for a pair of kinds is refused, except distance to curved faces, which main measures; and an angle with a planar face whose surface isn't a plane is refused, which 1.1.3 accepts".

### Departures found in M4.5's review

- **No centre distance from a circle to a plane or a straight edge.** FreeCAD 1.1.3's QuickMeasure (`0c4e125e44`, #23385: `circleCenterDistance`, `CircleToSurface`, `CircleToEdge`) measures from a circle's centre to another element, bounded, as "Center surface distance" (how far a hole is from a part's edge). The decision gives `center_distance` only where both elements have a centre (a vertex, a circle or arc, a cylinder's axis): a centre-to-bounded-face distance isn't a distance between centres, and one field keeps one meaning. **Decided by the maintainer (2026-10-25): a sixth field, `center_to_element`.** Where one element has a centre (a vertex's point, a circle's or arc's centre, a cylinder face's axis) and the other is a planar face or a straight edge: a point centre's least distance from the other as bounded, as `circleCenterDistance` measures it (the centre made a vertex, `BRepExtrema_DistShapeShape` from it to the element: `Op::PointDistance`, `silico_kernel::point_distance`; a vertex's is the pair's least distance, which is the same measure); a cylinder's axis's gap from a plane or line it's parallel to (by the test below), null where it isn't; null for anything else. FreeCAD takes any face or edge for the other element (a curved one too); Silico takes only a planar face or a straight edge, as approved (docs/design/m4.5-measure.md).
- **A cylinder's axis to a plane or a line is Silico's own.** FreeCAD's QuickMeasure has no such measure: `circleCenterDistance` starts from a circle's centre (a point), and `cylinderAxisDistance` is between two cylinders' axes (`center_distance`'s case); neither measures an axis against a plane or a straight edge. Silico's `center_to_element` adds it (the maintainer's decision, 2026-10-25, kept through M4.5's review): where the axis is parallel to the plane or line, the distance of the axis's point from the infinite carrier plane or line, the face's or edge's bounds ignored, asking the kernel nothing. So it isn't bounded the way a point centre's is: a hole's axis beside a face reads its gap from the face's plane however far along the plane the face ends, where the hole's rim's centre reads its distance from the face as bounded. An oracle case can't compare it with FreeCAD, which has no number for it.
- **What parallel is.** For `center_distance` (cylinders' axes), `normal_distance`, and `angle`, two lines or planes are parallel when the angle between them reads 0 at the nanodegree (about 8.7e-12 rad), one test for all three. FreeCAD's `cylinderAxisDistance` takes `gp_Lin::Distance`, parallel only within `gp::Resolution()`, so axes a hair off parallel in one plane read as meeting far away (about 0 apart); its `linesAreParallel` and `planesAreParallel` use `Precision::Angular()` (1e-12 rad). Silico's band is the angle as it reads, so a measure never says lines are parallel while `angle` says they aren't, or the reverse.
- **An angle between edges of two bodies that meet at a point.** FreeCAD main's `MeasureAngle::computeOriginEdgeEdge` (`760a72c33c`) measures at a shared vertex, or at any ends within `Precision::Confusion()` across objects, oriented away from that point (135 for two prisms touching at a corner). Silico measures at a shared vertex of one solid only (the decision's "topologically"), since the answer names the vertex, and a point where two bodies meet has no name: such edges read their lines' angle, 0 to 90 (45).

## FreeCAD tests

1.1.3 has one Measure test file, `tests/src/Mod/Measure/App/MeasureDistance.cpp`; main has four. No Python tests exercise the module (`TDPyTest.py` only imports it).

| FreeCAD test | What it checks | Status |
|---|---|---|
| `MeasureDistance.cpp` `testCircleCircle` (1.1.3) | Circles of radius 1 at (0,0,0) and (3,4,0): distance 5, components 3, 4, 0, the points the centres. | Port as the centre-distance field: 5 between the centres. The least distance is 3 (5 less both radii), by hand. |
| `testCircleCircleWithPlacement` (main) | The same circles placed at (10,0,0) and (10,0,5): 5, components 0, 0, 5. | Port with translate features (observed 5 on 1.1.3). |
| `testCurvedFaceDistance` (main) | A sphere's face (r 5) and a box's face at x = 20: 15. | Port (observed 15 on 1.1.3). |
| `testTwoBoxesMovedByContainers`, `testLinkedCompoundKeepsInternalLocation` (main) | Distances through containers and links: 50, 20. | Port the first with translated boxes: 50; links don't exist in Silico. |
| `testCurvedFaceValidSelection` (main) | The gate accepts a sphere's face. | Not ported: no gate; covered by the distance above. |
| `MeasureAngle.cpp` `testEdgeEdgePerpendicular`, `testFaceFacePerpendicular` (main) | 90 for perpendicular lines and planes. | Port (1.1.3 agrees, observed). |
| `testFaceEdgeLineToPlane` (main) | A 45° line against a plane: 45. | Port: 45 (1.1.3 gives 135). |
| `EdgeParallelToFaceNormal` (main) | A line along a plane's normal: 0 or 180. | Port the case, with 90 expected: the line is perpendicular to the plane. |
| `testCylinderAxisToEdge`, `testSkewCylinderAxes`, `testObtuseAxisPairFoldsDirections`, `testParallelCylinderAxes`, `testConeAxisToEdge`, `testCylinderAxisToPlane` (main) | Axes of cylinders and cones as lines: 30, 45, 30, 0, 30, 45. | Later, with axes in angles; 1.1.3 gives 150, 135, 150, 0, 150, 135. |
| `testValidSelectionAcceptsCylinderAndCone`, `testPrioritizedSelection*` (main) | The GUI's choice of measure. | Not ported. |
| `MeasurePosition.cpp` `testVertexNoPlacement`, `testVertexWithLocalPlacement` (main) | A vertex at (1,2,3); moved by (10,20,30), at (11,22,33). | Port with a translate (1.1.3 agrees, observed). The container cases aren't applicable. |
| `QuickMeasure.cpp` `SingleDiscKeepsDiscType` (main, `8234df1647`) | A disc (a planar face bounded by one circle) is typed `Disc`, not `Plane`. | Not ported: Silico's geometry type is the surface's, a plane (M4.4); a disc's radius is its circle edge's. |
| `QuickMeasure.cpp` `ParallelDiscsHaveNominalDistance`, `ParallelDiscAndPlaneHaveNominalDistance` (main, `8234df1647`) | Discs: two parallel discs 7.5 apart with axes 3 apart; a disc and a plane 8 apart. | Port as the planes' distance (7.5, 8; 1.1.3 agrees, observed) and the least distance (7.5 for the discs, which overlap in plan, observed); the disc type and axis distance are later. |

Silico's own, with expected values by hand: a box's opposite faces at its height, with their points; parallel faces that don't overlap (√475); skew and crossing lines; circles crossing, concentric, and coaxial, least and centre distances; a hole's wall's radius and diameter, and a half cylinder's; the angles of a 30°, 60°, 90° wedge (30, 60, 90 under any of decision 2's options); a chamfer meeting its top at 135° and an L-block's inside corner (the values decision 2 settles); lines at 60° and 120° from a common vertex, with a gap, and crossing at their shared midpoint either way round; a line at 30° to a plane, along its normal, and in it (30, 90, 0); the length of an ellipse against its perimeter (29.065344661643) and of a B-spline against a fine polyline; a refusal for each refused pair, naming both elements; every tied pair of a box's opposite faces, in the same order whatever order the worker's solutions come in; and the oracle's cases above, as M4.5's protected oracle cases.
