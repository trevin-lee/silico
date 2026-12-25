# Assembly

Parts placed against each other by joints: the study behind docs/roadmap/m8-assembly.md, a plan proposed and not yet scheduled. FreeCAD solves them with OndselSolver, which CLAUDE.md says to link and not port. **Section 7 ran it and found it returns poses that don't hold as success,** so the plan (its decision 7, the maintainer's to veto) proposes a solver of the core's own instead. Either way everything around the solver (instances, joints, where a joint sits on a part, what a solve means, what's reported) is ported as behavior.

## Sources

- **FreeCAD 1.1.3** (tag `145529fe74`, 2026-07-25), the oracle's release: `src/Mod/Assembly`, read with `git show 1.1.3:…`. Paths below are relative to it, and line numbers are 1.1.3's.
- **OndselSolver** (LGPL-2.1, C++17, no dependencies): a submodule of FreeCAD at `src/3rdParty/OndselSolver`, pinned by 1.1.3 to [`30e9b64e`](https://github.com/FreeCAD/OndselSolver/commit/30e9b64e8bf881d438d4b88834f9ba3674865418) (2025-08-31). Paths marked *OS* are relative to its `OndselSolver/`. 656 files, 27,000 lines of `.cpp`. Its theory is in github.com/Ondsel-Development/MbDTheory.
- **FreeCAD's main** at `876271d660` (2026-10-07) and **OndselSolver's** at `4be80ee` (2026-09-19), for what changed after 1.1.3.
- **The spike** (section 7): OndselSolver built with Silico's recipe on GitHub's hosted runners, on mechanisms worked by hand, and the same mechanisms in FreeCAD 1.1.3 itself; and a second one, which gives the solver every help found for it and compares it with another method.
- What SolidWorks and Fusion do is in docs/ux/solidworks.md and docs/ux/fusion.md, from the plan's PR.

**Main is not 1.1.3.** The module is young and moving: 1.1.3 reports no degrees of freedom, conflicts, or redundant joints at all (section 5), and main reports the first and last since `bb6832897a` (2026-01-22). This note says where main differs.

## The layers

| FreeCAD | What it does | Silico |
|---|---|---|
| `src/3rdParty/OndselSolver` | Positions rigid bodies so joints hold (Newton on Lagrange multipliers), drags, runs kinematics and dynamics | **Linked** in a `silico-assembly` worker, or not used at all (the plan's decision 7) |
| `App/AssemblyObject.cpp` (2,050 lines) | Builds a throwaway solver assembly from the joints on every solve; grounding, connectivity, drags, limits, simulation; writes placements back | The core: which bodies, which joints, in what order |
| `App/AssemblyUtils.cpp`, `UtilsAssembly.py` | Resolves a joint's references to a part and an element; classifies a distance joint by its two geometries; finds a joint's coordinate system from an element | The core, on the kernel's `describe` |
| `JointObject.py` | The joint object: its properties, recompute, pre-solve, its icons and panel | The document's joints, the gate, the core |
| `App/AssemblyLink.cpp` | A sub-assembly, rigid or flexible, its links and joints copied into the parent | A later step (the plan's decision on scope) |
| `CommandInsertLink.py`, `CommandCreateJoint.py`, `CommandCreateSimulation.py`, `Gui/ViewProviderAssembly.cpp` | Commands, the drag's modes, the solver message | Commands of the core; the app's behavior is SolidWorks', not FreeCAD's |

## 1. What an assembly is

- **An assembly** is an `App::Part` (`App/AssemblyObject.cpp`, 98): a container with a placement, an origin, a `Group` of components, and one `JointGroup` holding its joints. `CommandCreateAssembly.py` (60–100) makes one at a document's root, or inside another assembly. A document may hold parts, their features, and the assembly together; nothing makes an assembly a file of its own.
- **A component** is anything in the group with a shape and a `Placement`: a body or primitive itself, or, as a rule, an `App::Link` to one. A link may point into another file, through `PropertyXLink`, which stores the file's path and the object's name there, and FreeCAD's document loader opens it. The assembly stores the component's `Placement`; the link adds nothing else. Link arrays (`ElementCount`) are several components in one object, their own placement forced to the identity and moved into their elements (`ensureIdentityPlacements`, 1963–1992).
- **A grounded part** is one a `GroundedJoint` names (`JointObject.py`, 1215–1260; its `ObjectToGround`). `getGroundedParts` (754–800) adds the assembly's own origin, always, and every datum at its root that isn't attached. Inserting the first part offers to ground it (`CommandInsertLink.py`, 470–535). Grounding fixes a part where it stands: `fixGroundedPart` (818–844) puts a marker on the solver's assembly at the part's placement, one on the part at its origin, and a fixed joint between them, so a grounded part is still a solver body with six equations.
- **A sub-assembly** is an `AssemblyLink`. *Rigid* (the default, 62–69) is one body, as its own file solved it. *Flexible* brings its components and joints into the parent's solve: links to each component are made in the parent's document (`synchronizeComponents`, 314–498) and each joint is copied, matched by its position in the list and kept alike property by property (`synchronizeJoints`, 546–611, which doesn't copy `Angle`). A flexible one can't be grounded, and switching deletes a grounding (`onChanged`, 98–226).
- **Recompute solves.** `execute` (127–138) solves when the preference `SolveOnRecompute` is on; otherwise only *Solve Assembly* does. A placement moved by hand is written to the file whether the joints hold or not.

## 2. Joints

A joint is two coordinate systems and a type (`JointObject.py`, 167–173). Its properties (197–467):

- `Reference1` and `Reference2`: a component, and two element paths in it, the element picked and the point on it (`["Body.Pad.Face6", "Body.Pad.Vertex7"]`).
- `Placement1` and `Placement2`: the two coordinate systems (*JCS*), relative to the object each element is on, computed from the references on every recompute unless `Detach1` or `Detach2` says they're kept as given.
- `Offset1` and `Offset2`: placements multiplied on after.
- `Distance`, `Distance2`, `Angle`, `Suppressed`, and the limits: `LengthMin`, `LengthMax`, `AngleMin`, `AngleMax`, each with an `Enable…` switch.

The thirteen types (65–79), and the solver joint each becomes (`makeMbdJointOfType`, 1098–1176):

| Type | Solver's joint | Constraints | Holds |
|---|---|---|---|
| Fixed | `ASMTFixedJoint` | 6 | Origins together, three direction cosines zero |
| Revolute | `ASMTRevoluteJoint` | 5 | Origins together, z axes parallel |
| Cylindrical | `ASMTCylindricalJoint` | 4 | One origin on the other's z axis, z axes parallel |
| Slider | `ASMTTranslationalJoint` | 5 | As cylindrical, and not turned |
| Ball | `ASMTSphericalJoint` | 3 | Origins together |
| Parallel | `ASMTParallelAxesJoint` | 2 | z axes parallel |
| Perpendicular | `ASMTPerpendicularJoint` | 1 | z axes square |
| Angle | `ASMTAngleJoint`, or parallel at 0 mod 360° | 1, or 2 | cos of the angle between z axes; the angle's sign is dropped (`fabs`, 1129) |
| Distance | by the two geometries, below | 1–3 | |
| RackPinion | `ASMTRackPinionJoint` | 1 | `x + r·θ` constant; needs a slider and a hinge beside it |
| Screw | `ASMTScrewJoint` | 1 | `2π·z − pitch·θ` constant; needs a slider or cylindrical |
| Gears, Belt | `ASMTGearJoint` | 1 | The two turns in the ratio of the radii; a belt's second radius negated |

**A distance joint** is classified by the elements picked (`getDistanceType`, `App/AssemblyUtils.cpp`, 154–373; `makeMbdJointDistance`, 1178–1335), its two sides swapped to a set order first, which writes to the joint:

| Elements | Joint | Distance used |
|---|---|---|
| Point, point | Ball if under 1e-7, else sphere–sphere | as given |
| Line, line; line, circle; circle, circle | revolute–cylindrical | plus each circle's radius |
| Plane, plane | planar | offset |
| Plane, cylinder | line in plane | plus the radius |
| Plane, sphere | point in plane | plus the radius |
| Plane, torus; torus, torus | planar | as given |
| Cylinder, cylinder; cylinder, torus | revolute–cylindrical | plus both radii, a torus's taken as 0 (`getFaceRadius`, `App/AssemblyUtils.cpp`, 119–136) |
| Cylinder, sphere; torus, sphere | cylindrical–spherical | plus the radii, the torus's 0 again |
| Sphere, sphere; point, sphere | sphere–sphere | plus the radii |
| Point, plane; point, curve | point in plane | as given |
| Point, cylinder; point, line | cylindrical–spherical | plus the radius |
| Line, plane | line in plane | as given |
| Anything else | planar | as given |

So a distance of 0 between a plane and a cylinder is tangency, and one between two cylinders is two outsides touching; there's no inside contact but by a negative distance. The last row is a silent fallback, and it takes ordinary picks: a line and a cylinder, a sphere, a cone, or a torus; a circle and any face, a plane's among them; a point and a cone or a torus; and any two faces with a cone or a spline (`AssemblyUtils.cpp`, 310–353). Each becomes two z axes held parallel and one plane's offset, whatever was meant.

**What the solver holds isn't always what the name says:**
- *An offset has a side:* a plane's is measured along the first marker's z, (r_J − r_I)·z_I (*OS*'s planar, line in plane, and point in plane), so the sign says which side of the plane the second lies.

- *Parallel* and *revolute* zero two direction cosines, so z axes that point opposite ways hold as well as z axes that point the same way.
- *Fixed* and *slider* zero cosines too (`x·y`, `x·z`, `y·z` products), so *fixed* holds at four orientations: the one meant, and half a turn about each axis. Nothing in the solver tells them apart; the start does.
- *Perpendicular* and *angle* have a zero gradient where the z axes are parallel.

FreeCAD's answers are all before the solve, where a joint is made or edited:

- **Pre-solve** (`matchJCS`, `JointObject.py`, 918–980): for Fixed, Revolute, Cylindrical, Slider, and Ball, whichever part isn't connected to ground without this joint is moved, with everything downstream of it, so the two systems coincide, or coincide turned half about x if that's nearer. If both are connected nothing moves. *Reverse* does the same the other way round.
- **Never parallel** (`preventParallel`, 992–1035): for Angle and Perpendicular, a part whose z axis is parallel to the other's is turned 10° about its x axis first ("Angle and perpendicular joints in the solver cannot handle the situation where both JCS are Parallel").

Both write placements the user didn't ask for, and neither runs when a file is edited or merged.

## 3. Where a joint sits on a part

`findPlacement` (`UtilsAssembly.py`, 986–1124) takes the element and the point:

| Element | Origin, the point being the element itself | Origin, with a vertex or edge as the point | z axis | x axis |
|---|---|---|---|---|
| Nothing: the part whole | the part's origin | | the part's z | the part's x |
| Vertex | the vertex | | the part's z | the part's x |
| Circular edge | its centre | the vertex | the circle's axis | OCCT's own for the circle |
| Straight edge | its middle | the vertex | along the edge, to 10 decimals | OCCT's `gp_Ax2` rule from the normal |
| Any other edge | **the shape's (0, 0, 0)**, nothing being set (1027–1035) | the vertex | the part's z | the part's x |
| Planar face | its centre of gravity | the vertex, or a circular edge's centre | the plane's normal | the surface's own |
| Cylinder | the axis's point nearest its centre of gravity | the vertex; a circular edge's centre; where another cylinder cuts it, the axes' crossing | the axis | the surface's own |
| Sphere, torus; cone | the centre; the apex | the vertex, or a circular edge's centre | the surface's | the surface's own |
| Any other face | the centre of gravity | the vertex, or a circular edge's centre | the part's z | the part's x |

- **A distance joint ignores the point** (`JointObject.py`, 896–898): it always sits as the middle column has it.
- **The point is the one nearest the pointer** when the element was clicked (`findElementClosestVertex`, 460–580): its vertices, arc centres, line middles, or centre.
- **A planar face's centre of gravity moves** when any hole or boss changes the face, and every joint placed there moves its part with it, in silence. SolidWorks' coincident takes the plane alone, which has no such point.
- **The x axis is OCCT's:** the parametrization's, or `gp_Ax2`'s choice from the normal, so *fixed* and *slider*, which use x, turn a part by whichever axis OCCT's construction of that face happened to choose.
- **An "Edge" as the point of a face is numbered within the face,** not the object (1073–1088), unlike every other reference.
- **References go through FreeCAD's element names.** A reference that no longer resolves becomes `?Face6`, `execute` raises *Broken link* (816–836), and `getJoints` leaves out a joint in error (655): the assembly solves on without it, and the part it held is free. Its message is on the joint alone.

Limits: a joint's *Length* or *Angle* minimum and maximum, for Slider and Cylindrical, and Revolute and Cylindrical (`makeMbdJoint`, 1367–1471). A minimum above its maximum is swapped in the document as it solves (1381–1394). Each is written into a string with six decimals and parsed by the solver's expression parser (`std::to_string(maxAngle) + "*pi/180.0"`), so a limit is rounded to 1e-6 mm or degrees. Limits are left out of a simulation (1367).

## 4. Building and solving

`solve` (`App/AssemblyObject.cpp`, 140–185) makes a new solver assembly each time:

1. **Ground:** each grounded part, fixed as above. (It returns −6 when nothing is grounded, which can't happen: the origin always is.)
2. **Joints:** `getJoints` (639–688) leaves out a joint that's suppressed, in error, missing a part, or from a part to itself; `removeUnconnectedJoints` (923–956) then drops every joint not joined to ground through others, so **a mechanism not connected to ground isn't solved at all**, with no message. RackPinion, Screw, Gears, and Belt don't count as connections (897–906).
3. **Parts:** one solver body for each part a joint reaches, of mass 1 and inertia 1, 1, 1 at its origin (1821–1845), its placement the start; one marker for each side of each joint. A dragged part's mass is set to 10 (`setObjMasses`), which nothing reads: `getObjMass` has no caller.
4. **`runPreDrag`:** one position solve, limits ignored.
5. **Placements back** (`setNewPlacements`, 477–505), each changed one written.

An exception is −1 and a console line, *Solve failed*.

**The solver's position solve** (*OS* `System.cpp`, 114–126; `SystemSolver.cpp`, 169–174; `PosICNewtonRaphson.cpp`):

- Unknowns: each body's origin (3) and Euler parameters (4), and a multiplier for each constraint. The equations minimise a weighted distance moved from the start, subject to every constraint: 1e6·m/m_max + 1e3 on each coordinate, 1e6·J/J_max + 1e3 on three Euler parameters, 1e3 on the fourth (`Part::fillqsuWeights`). Millimetres and unit-free parameters share one norm, so **which solution is nearest, and when the iteration stops, depend on the size of the parts in millimetres.** Its own scaling to characteristic units is computed and then thrown away for ones ("for debug", *OS* `ASMTAssembly.cpp`, 1124–1125).
- Newton with sparse elimination. When the matrix is singular, `GESpMatFullPvPosIC` eliminates with full pivoting in three blocks, essential constraints first, then displacements, then perpendicularities; the first pivot under 4ε ends it, and **every row left is called redundant and dropped** (`doPivoting`). Whether the dropped rows' right-hand sides agree isn't looked at. `PosICNewtonRaphson::run` then starts again from the start pose without them, in a `while (true)` with no count.
- **Convergence is by the step alone** (`NewtonRaphson::isConvergedToNumericalLimit`): it compares a step's norm with itself (`dxNormIterNoOld = dxNorms->at(iterNo)`) and takes `iterNo / iterMax` in integers, so what it does is stop at the fourth step under 1e-2, or at a step under 2.2e-16. The step counts the multipliers too: it's the root mean square over every unknown, bodies' and constraints' alike. The constraints' own errors aren't read.
- `solve` called `runKINEMATIC` until `f67b854aad` (2025-09-29), which solves again with the dropped rows put back until the same set drops twice (`needToRedoPosIC`, *OS* `SystemSolver.cpp`, 105–142); it was changed to `runPreDrag`, which doesn't, for errors with limits.

## 5. What's reported

- **Degrees of freedom: none.** `lastDoF` is 6 × the number of components, grounded ones too, set at construction and before each solve (112, 142), and nothing subtracts from it.
- **Conflicting, redundant, partially redundant, malformed, and failed to converge: none.** The GUI's solver message has a line for each (`Gui/ViewProviderAssembly.cpp`, 1684–1750), and the flags they read are set false when the assembly is made (103–108) and never again: `3ce9452771`, "UI setup, App not implemented yet". So 1.1.3 always says *Under-constrained: 6n Degrees of Freedom*, for a solved assembly, a conflicting one, and a failed one alike.
- **On main** (`updateSolveStatus`, since `bb6832897a`), the freedom is 6 × (bodies + 1) less every constraint of every joint, those dropped as redundant included, so a door on two hinges reads −4; and a joint is redundant when any one of its constraints was dropped. The first solve's dropped rows are the whole test: a conflict is listed as a redundancy.
- **A joint left out** (broken, unconnected, bundled) is at most a console line.

## 6. Dragging

- `preDrag` (259–295) solves with `bundleFixed`: parts joined by fixed joints become one body with offsets (`getMbDData`, 1766–1811), and a joint between two parts of one bundle is ignored with a warning, "conflicting or redundant" (`isMbDJointValid`, 1743–1764: "The solver crash when fed such a bad joint"). Parts not connected to ground aren't dragged by the solver.
- **What the pointer moves** (`findDragMode`, `Gui/ViewProviderAssembly.cpp`, 892–1010) comes from the joint nearest ground: a revolute turns the part about its axis, a slider slides it, a cylindrical slides it and turns it, a ball turns it about its centre, a plane–plane distance moves it in the plane, a fixed one passes the drag upstream; with no joint, the part and everything downstream move freely and nothing is solved. Each move is the part's placement worked out from the drag's start (`tryMouseMove`, 468–619), but for one moving freely, which goes on from where it is (594–599).
- `doDragStep` (297–347) writes the dragged parts' placements into the solver and runs one step: a solve from there with 1e6 on the dragged parts' origins and 1e3 on everything else (so its angle is asked for a thousand times more weakly), then, if a limit is broken, solves with the broken limits held one at a time (*OS* `PosICDragLimitNewtonRaphson.cpp`, 38–62). **Limits act in drag steps only.**
- A step that fails is tried again at a half, a quarter, an eighth, and a sixteenth of the way, and then every part is put back (*OS* `ASMTAssembly.cpp`, 1347–1420). FreeCAD isn't told. It refuses a step that moved a grounded part by more than 1e-7 (`validateNewPlacements`, 366–399; "It can happen that they flip"), and swallows any exception (344–346).
- `runPostDrag` builds and solves the solver's system once more, and FreeCAD doesn't read what it gives.
- **A simulation** (187–220) adds a motion to a joint, a formula of `time`, and runs `runKINEMATIC` over an interval; frames are read back one by one. `runKINEMATIC` swallows the solver's own stopping error (*OS* 1442–1451), so a simulation that stops early shows its frames and says nothing.

## 7. The spike: what OndselSolver answers

The pin, built with Silico's recipe on GitHub's hosted runners (ubuntu-24.04, x86-64) and driven as `AssemblyObject.cpp` drives it: a marker and a fixed joint for each grounded part, a marker for each side of each joint, `runPreDrag`, then `updateMbDFromAssembly` and `runDragStep` to drag. Every case ran three times in processes of its own, and each answer was judged from the poses alone: how far apart each joint's two sides end up, and how far a grounded part moved. A joint *holds* within 1e-6 mm and 1e-6 of a sine or cosine; one far seed is wrong at only 3.5e-6 mm, and no other is near the line. **One thing FreeCAD does first was left out:** its pre-solve (section 2), which puts a part in place when a joint is made in its dialog, and doesn't run when a file is edited or merged. The harness is in this branch's history ([`d07b9836`](https://github.com/trevin-lee/silico/commit/d07b98369b98cdf1499f516d9236e8bf615927f4)): `spike/ondsel/`, its cases in `spike.cpp`, its closed forms in `check.py`.

**It got every random assembly without a loop right that started within a few millimetres, and can't be trusted beyond that.** Success is what `runPreDrag` returning means; *off* is the worst joint's error in the poses it returned.

| Mechanism | By hand | It returns |
|---|---|---|
| A hinge, from 6 mm and 10° off its axis | (0, 0, 0), 1 freedom | Right, to the bit |
| A slider, from 5 mm off its rail and turned 20° | (10, 0, 0), 1 freedom | Right |
| The same with a maximum of 5 mm | 5 | **Success** at 10: limits don't act in a solve |
| Slider pulled to 20 and −20, limits ±5 | 5, −5 | Right |
| Hinge dragged to 90°, its limit 45° | (35.355339, 35.355339) | Right |
| Four-bar linkage (40, 100, 80 over 100 mm) | closes, 1 freedom, 3 equations repeated | Right, 1.4e-14 mm |
| Two 70 mm links over 100 mm, elbow up; down | (50, ±48.989795) | Right |
| **A door on two hinges that match,** from 4 mm off and leaning 4° | upright, 1 freedom, 5 repeated | **Success with the frame it hangs on leaning 1.8°.** The door leans with it, so both hinges hold and only the ground has turned. It dropped six equations as repeated, one of them the *grounded frame's*. Solved again, it leans half as far |
| The door's upper hinge 0.5 mm out; 10 mm short | can't hold | Throws `vector` (an index out of range, not a verdict) |
| The door's upper hinge 10 mm out | can't hold | **Success,** 7.23 mm off, the frame leaning too. In FreeCAD, started shut and not leaning, −1 |
| One part fixed at two places 10 mm apart; fixed and hinged the same | can't hold | **Success,** 10 mm off |
| Two grounded parts 50 mm apart, and a distance of 30 mm between them | can't hold | **Success,** 20 mm off |
| Links of 30 and 40 mm over 100 mm | 30 mm short | Throws `vector` |
| Links of 60 and 40 mm over 100 mm, from bent | straight, just | **Success,** 11.07 mm off |
| Two 70 mm links over 100 mm, from straight | either elbow | **Success,** 40 mm off |
| A fixed joint, its part starting 60° round | (1, 0, 0) for x | Right |
| The same from 100° or 170° | the same | **Success,** half a turn round (section 2) |
| Perpendicular, or 30°, from parallel | a lean | **Success,** unmoved: the one equation dropped as repeated |
| One joint alone, two points 5 mm apart, from 16 mm; one alone, a point 5 mm off a plane | holds | Throws `iterNo > iterMax` |
| The four-bar a thousandth its size, a hundredth, and a hundred times | closes | Right |
| Two points together, asked to be 10 mm apart; a joint from a part to itself | any way; refused | **Crashes** |
| A start that isn't finite | refused | **Success,** its pose NaN |

**A thousand random assemblies** of 1 to 5 parts and up to 8 joints of eight types. Half are *solvable*, made from poses that hold every joint and then moved, *near* (up to 5 mm along each axis and 10°) or *far* (40 mm and 90°); the rest have joints placed at random, so most contradict each other, and success with every joint holding is luck.

| | Holds | Success, but doesn't | Throws | Still going after 20 s |
|---|---|---|---|---|
| Solvable, near, no loops (62) | 62 | 0 | 0 | 0 |
| Solvable, near, with loops (188) | 149 | **18** | 21 | 0 |
| Solvable, far, no loops (62) | 33 | **20** | 9 | 0 |
| Solvable, far, with loops (188) | 41 | **92** | 55 | 0 |
| Random joints (500) | 41 | **209** | 244 | **6** |

So one solvable assembly with a loop in five fails from a start a few millimetres off, nearly half of those as success.

**A grounded part moves in most of the wrong answers:** in 15 of the 18 near and 89 of the 112 far. In 9 and 16 of those every joint holds, and only the ground has turned under them. That comes of how FreeCAD grounds a part, as a free body on a fixed joint whose equations can be dropped like any other (section 1). The solver can also hold a part outright (`ASMTPart::isFixed`), which FreeCAD doesn't use; the comparison below does.

Which way a joint faces was asked of fixed and slider joints alone. It's all that's wrong in none of the 130 wrong answers to solvable cases, and in 23 of the 209 to random joints.

**FreeCAD 1.1.3 answers the same,** in the oracle's environment on Linux, its own `AssemblyObject::solve` on eleven of these mechanisms, each joint's two systems given (`freecad_probe.py`): the hinge, the elbow, and the slider's 10 mm alike; the matching door returned as solved with **the grounded frame's own placement written, leaning 1.8°,** the same six digits as the spike; the door 10 mm out returned 7.23209 mm off, and the part fixed twice 10 mm off, both 0, which is success; the half-turned fixed joint too; −1 for the 0.5 mm door, the short door, and the short links, every placement kept; and two points together asked to be 10 mm apart end FreeCAD with a segmentation fault, `PartFrame::removeRedundantConstraints` under `AssemblyObject::solve`. So these are FreeCAD's results too, not an artefact of how the spike drives the solver, and an oracle case is only as good as its own joints' errors.

**Why.** Most of the faults are one of these in *OS*, all but the index still there at `4be80ee`:

- **A dropped equation is never looked at again.** Full pivoting ends at the first pivot under 4ε, everything below is called redundant, and the solve goes on without it. Rows that only nearly repeat at the start pose, or that contradict, are dropped the same way, whoever they belong to (section 4). `asmt->solve()`, which FreeCAD used until `f67b854aad`, puts them back and solves again, and does better: the door is right, and of the random assemblies near, 225 hold, 5 are wrong, and 20 throw; far, 113, 64, and 73; with random joints, 46, 226, 222, and 6 still going. By hand it still returns success for the part fixed twice, the part fixed and hinged, the two grounded parts, both flat linkages, the fixed joint from 100° and 170°, both leans from parallel, and the two lone distances (11.1 and 9.18 mm off), and it throws for the doors that can't hold, the short links, and a limit.
- **Convergence is the step's size, in millimetres, never the joints' error** (section 4).
- **An index one past the end** in the back substitution (`GESpMatFullPv.cpp`, 118–119), fixed upstream by `9e8a885`: the `vector` throws. In the latest version 19 of the 21 near throws are gone, and all 19 are wrong answers instead.
- **`PosICNewtonRaphson::run` catches a singular matrix without a list of redundant rows and uses the list anyway** (`PartFrame.cpp`, 149, a null pointer): a gradient of nothing, as two coincident points' distance has. A segmentation fault, so FreeCAD goes down with it. And the loop that restarts without the dropped rows has no count, so it can go round for ever.

Two more aren't explained by these: a lone distance and a lone point off a plane, which are one equation each and run out of steps; and the simulation of the four-bar, whose crank a motion turns, which ends in a segmentation fault (`EndFrameqc.cpp`, 102) at the pin and at the latest. The half turns of a fixed joint are the equations' own (section 2).

**The latest** (`4be80ee`) is no better at being right as FreeCAD asks it: near 211 of 250 hold and 37 return wrong; far 74 and 159; seven hang; the same crashes. What threw returns wrong poses instead. It is faster (below).

**Drags.**

- **A drag that turns a part about its own origin loses to whatever the part must carry.** The drag weighs the dragged parts' origins at 1e6 and all else at 1e3 (section 6), and a crank's origin, on its pivot, doesn't move. (The comparison below moves the origin to the point that's dragged, which FreeCAD doesn't.) Turned 5° a step through a whole turn, as FreeCAD's drag of a hinge turns it, the four-bar's crank stays within half a degree of where it started until it's asked for more than 125° at once, then jumps half a turn; every joint holds throughout. A pinion of 20 mm turned 90° moves its rack 0.18 mm, not 31.4; a screw of 2 mm pitch turned 90° rises 0.01 mm, not 0.5. A gear, whose partner carries nothing, follows to 1.25°.
- **A parallelogram turned through flat** comes out crossed, as any solver without a memory may: at 180° both ways are as near. The crank asked for 180° stayed at 60.2° while the rocker went over from 60° to 253°.
- **The recorded backhoe** (13 parts, 17 joints; 23, 5, and 6 steps) replays the same twice, 12 ms a step.

**Determinism.** Every case was the same in its three runs, and 200 of the random ones run again were the same. **macOS arm64 gives the same bytes as x86-64 Linux,** shown by the second spike below on 2,042 cases, as FreeCAD asks it and with the helps up to the placed parts ([its run](https://github.com/trevin-lee/silico/actions/runs/51662629045)), built with Silico's recipe and shim; the first spike's own half on macOS never got a runner. The import check passes but for `tgamma` (section 8). Solving a found answer again moves it by up to 1e-14, and from the answer rounded to 1e-6 mm by up to 7e-7: **an answer isn't a fixed point,** so a stored pose that holds must not be solved again.

**Cost,** on a hosted x86-64 runner: a solve timed once, and a drag step's median, with its 95th percentile where that's far off:

| | Solve | A drag step | The latest's |
|---|---|---|---|
| Four-bar | 1.7 ms | 0.8 ms | |
| A chain of 5; 10 | 0.6; 1.1 ms | 1.0; 2.1 ms | |
| A chain of 20 | 2.2 ms | 4.4 ms (p95 29) | 5.0 ms |
| A chain of 50 | 7.4 ms | 17 ms (p95 405) | 20 ms |
| A chain of 100 | 22 ms | 746 ms (at worst 1,738) | 70 ms |
| A plate and 10 bolts; 50, each fixed to it | 1.3; 8.0 ms | 1.4; 10.5 ms | the same |

**Both solvers on the same cases.** To know whether these mechanisms are hard or the solver is, and how much of it can be mended, a second spike gave OndselSolver and a damped least-squares solver one file of 2,042 cases: 42 worked by hand, the thousand random ones above, and a thousand made afresh of fixed, revolute, cylindrical, slider, ball, parallel, planar, perpendicular, and angle joints alone. One judge reads both, as above but for two things: a length holds to a billionth of the assembly where that's more than 1e-6 mm, and a part that ends half a turn round from how its joint was drawn, with every joint holding, is counted apart, as *facing the other way*. On x86-64 Linux, each of OndselSolver's cases ran in a process of its own, eight at once, for 20 s at most if random and 240 s if not; the other solver's ran one after another in one process, its steps its only bound. Solving a hinge first, so that no case pays for its process's start, takes at most 0.5 ms off OndselSolver's middle times and changes no byte. It's on the branch `spike/assembly-solvers` ([`e15c9a89`](https://github.com/trevin-lee/silico/tree/e15c9a89a01e091c7c87fd2cd3bbbba022a0f2b1/spike)), which is never merged.

OndselSolver was given its help a rung at a time, each keeping the ones before it. *Wrong* is success with poses that don't hold, or on ground that moved; 1,257 of the random cases can hold for certain, and most of the other 743, joints anywhere with loops, contradict themselves:

| Rung | Near (500): right, wrong, refused | Far (500) | No loop, joints anywhere (257) | Loops, joints anywhere (743): right, wrong |
|---|---|---|---|---|
| As FreeCAD asks it | 429, 44, 27 | 161, 224, 108 | 51, 92, 78 | 13, 378 |
| The indices as upstream mended them, the null list refused, 20 restarts at most | 429, 44, 27 | 161, 223, 109 | 51, 92, 78 | 13, 378 |
| Dropped equations put back and solved again, up to 10 times, as `runAllIC` does | 465, 6, 29 | 234, 99, 151 | 56, 64, 98 | 15, 232 |
| Grounded parts held by `isFixed` | 484, 6, 10 | 289, 109, 81 | 54, 89, 72 | 12, 420 |
| Lengths over the assembly's size; limits by one drag that goes nowhere | 492, 4, 4 | 328, 83, 78 | 53, 90, 68 | 15, 425 |
| Each answer checked, and solved again from where it ended, up to 10 times | 492, **0,** 8 | 336, **0,** 152 | 53, **0,** 156 | 17, **0** |
| Where that fails, each part first put where the first joint to reach it wants it | **499,** 0, 1 | 461, 0, 26 | 209, 0, 0 | 61, 0 |
| Upstream's `9992565` (a last elimination that succeeds is an answer, not "To be implemented"), and equations named by a count | 499, 0, 1 | 466, 0, 21 | 207, 0, 0 | 61, 0 |
| Where that fails, four nudges off the start, the same as the other solver's | 499, 0, 1 | 478, 0, 8 | 207, 0, 0 | 66, 0 |
| The matrices' rows as flat arrays | *the same bytes* | | | |
| An answer facing the other way counted as none | 499, 0, 1 | **491,** 0, 9 | **257,** 0, 0 | 79, 0 |
| Starts given up once solving again doesn't halve the error | 499, 0, 1 | 490, 0, 10 | 257, 0, 0 | 79, 0 |
| A drag's staying put weighed at a millionth of its cursor, not a thousandth | *the same* | | | |
| *Damped least squares* | *500, 0, 0* | *499, 0, 1* | *257, 0, 0* | *125, 0* |

What's missing from a row faces the other way: 14 far, 50 without a loop, and 46 with, before the rung that counts them as none, and none for least squares. "Refused" counts what was stopped at its limit of time, 5 as FreeCAD asks it and none after. The wrong answers are rarely near the line (the least, one of the near, is 5e-6 of a sine off): far, by a second judge's own arithmetic from the raw poses, 205 of the 224 miss a joint by more than 1 mm or 1°, and the other 19 hold every joint on ground that turned, by 0.16° to 179°. (24 of the 44 near are the ground's too. Carrying the whole assembly back with its ground would mend all of those, as `isFixed` does.) Of the 743, no other than the 125 was found that can hold, from 400 random starts each. Every rung that ran twice gave the same bytes, and the rungs as far as the placed parts, and least squares, gave the same bytes [on macOS arm64](https://github.com/trevin-lee/silico/actions/runs/51662629045) as on Linux.

- **The rungs are small** but for one: some 15 lines in the solver, 140 around it, and 170 for the flat rows. So every wrong answer can be caught, and most mended, without changing how it solves. Two things were left out: a mended test of convergence, which read a step against itself and not the one before, and changed next to nothing; and joining fixed parts into one before the solve, as FreeCAD does to drag, since only 4 of the refused assemblies that can hold for certain have a fixed joint.
- **By hand,** the matching door comes right by putting the dropped equations back, or by holding the ground outright, each alone; two points at one place, the half turns, and the leans from parallel by placing the parts; two links lying straight by a nudge. The links that just reach are refused to the end.
- **Its time at size was its storage.** A scissor lift of 101 parts and 151 joints, each part 1 mm and 1° out, comes back as solved after 26 s as FreeCAD asks it, with joints up to 5 mm and 7° off and 11 of its parts' turns no turns at all, and right after 79 to 119, 109 to 166, and 20 to 32 s on the rungs from the third. Profiled, 99% of that is in factoring 31 matrices of some 1,500 rows:

  | Which elimination | Times | On `std::map` rows | On flat ones |
  |---|---|---|---|
  | `GESpMatParPvPrecise`: partial pivoting, the unknowns in the order given; 18,361 entries become 321,019 | 20 | 15 to 22 s | 0.6 s |
  | `GESpMatFullPvPosIC`: full pivoting, which finds the repeated equations | 4 | 5 s | 0.3 s |
  | `GESpMatParPvMarkoFast`: the quick one, tried first; it finds each matrix singular | 7 | 0.1 s | 0.05 s |

  Each row is a tree map, so every entry that fills in is an allocation and every sum a walk. The same eliminations on flat arrays (`GESpMatFullPvPosIC` and `GESpMatParPv`, some 170 lines) give all 2,042 answers their same bytes, and the lift in 1.1 s. Of what's left, 0.6 s is the filling in, which an order chosen for it would cut; it wasn't tried.
- **A drag stops short of its cursor,** since the solver weighs where the parts are against where the cursor is, 1e3 to 1e6: raising the lift, 3 mm behind. `PosICDragNewtonRaphson`'s 1e3 made 1 brings every drag here within 0.003 mm in the same time: 27 ms a step for the lift, 19 for a chain of 100, 7 for one of 50. (Asking the same step again up to ten times does it too, at two to five times the cost.)
- **What can't hold takes it long to refuse,** since every start is tried: 0.05 to 0.07 s in the middle for the 743 with loops, at most 0.6, where least squares takes 0.0002, at most 0.003. Giving up a start that stalls made that some two and a half times quicker, and lost one assembly.
- **The latest, given the same rungs, gives the same bytes** as the pin on every case, with one line more, some 1.3 times slower in the one run. Its `PosICDragNewtonRaphson::initializeGlobally` sets a drag's weights and then writes the masses' over them (the pin has it the other way round), so as it stands the lift's top trails its cursor by 1.1 m and a chain of 100's end by 0.3.
- **Two of the first spike's hand cases come out otherwise here,** from starts that differ in their last bits, their parts named otherwise, by which the solver orders them (section 8): the short door is called solved, not thrown (FreeCAD refuses it), and the links that just reach are refused, not 11 mm off. Which of the two wrong ends it comes to hangs on that little.
- **Damped least squares** (some 900 lines of Rust, `libm` its only library) puts every joint's error in one sum, lengths over the assembly's size and angles in radians, drops nothing, factors blocks of 6 a part by a sparse Cholesky, nudges a start with no gradient a set way, and is bounded at 1,000 steps. It gets 41 of the 42 by hand, all but a drag of a chain of 100, which falls behind its cursor over the last 5 steps of 30, 6.8 mm at the end (OndselSolver, with every rung, gets 41 too, all but the links that just reach); the lift in 1.1 ms, and 4.3 ms a step raised; the random ones started near in 0.01 ms in the middle, where OndselSolver takes 1.1 to 2.7. Of the first thousand's solvable cases, 140 near and 146 far are made of those nine joints too, and it holds all 286. The one solvable case it refuses has two points a set distance apart in it, and OndselSolver, fully helped, holds it. OndselSolver refuses 11 it holds, and 46 more of the 743. What can't hold is refused with the error shared evenly: 0.11 mm and 0.12° at each hinge of the door 0.5 mm out, 5 mm at each joint of the part fixed twice, 10 mm at each of the short links' three. It's a prototype, with nobody's use behind it.
- **How the two drag.** Least squares' drag was changed three times on the drags it's judged by. So eight more were written once it was done, and it wasn't changed after. OndselSolver's last two helps were written with them, but not for them: the rung before those gets all eight too. The eight are a crank round in 30° steps, a slider-crank drawn nearly to both its ends, a lift lowered, a door, chains pushed in, drawn aside, and pinned at both ends, and links on balls drawn along a helix. Both solvers got all eight, OndselSolver with every rung within 0.0014 mm; as FreeCAD asks it, it trails in five, once by 22 mm. But they differ in how: least squares weighs staying put at next to nothing, so it turns a link of the five chains with a free end by up to 30° to 89° in one step, and by more than 10° in 135 of their 180 steps, where OndselSolver, with every rung, turns none by more than 9°. And they leave the chains in different shapes: OndselSolver, with every rung, keeps the zigzag these chains start in and closes it evenly, its neighbours up to 66° to 119° apart at a drag's end, least near the cursor (171°, by the cursor, in the chain pushed straight in); least squares ends in a smooth curve (5° to 19°, but for 138° past the held link of the chain drawn by its middle). **The small turns come from one rung, lengths over the assembly's size,** and so, it seems, does the zigzag, whose shape wasn't compared at that rung alone. Neither comes from how OndselSolver drags by itself: as FreeCAD asks it, it turns a link of these chains by up to 36° to 178° in a step. In the chain of 100, that rung brings the largest turn from 71° to 6.4° and the end from 45 mm behind its cursor to 2.7; the last rung, staying put weighed less, then brings the end to its cursor (0.003 mm) and leaves the shape as it was.
- **How far each moves an assembly to solve it depends on what's counted.** Of 988 solvable cases both held, least squares moves the joints' places less in 564 and more in 88; it turns the parts less in 474 and more in 92; but it moves the parts' origins less in only 71 and more in 705, since OndselSolver weighs origins and least squares the joints.
- **Limits and held values inside loops, and what can't hold at a hundred parts,** were run after all that ([the run](https://github.com/trevin-lee/silico/actions/runs/51690799120); least squares with each part turning about its own origin, the setting the plan takes). Of 1,000 random assemblies made to have a solution, OndselSolver with every rung gets 963 right and refuses 37, and least squares 999 and 1; as FreeCAD asks it, 359 are right and 470 are called solved and wrong: 290 miss a joint, 65 more moved the ground, and 115 more pass a limit, which FreeCAD ignores in a solve. Dragged into a limit inside a loop, OndselSolver stops in all four cases tried, and least squares in three: a crank kept under 120° it takes on to 180° once the cursor is past 150°. At a hundred parts OndselSolver with every rung takes 19 to 70 s to refuse what can't hold, at fifty 5 to 18, and at twenty 1.4 to 2.9, and least squares 0.04 at most ([five rounds of each](https://github.com/trevin-lee/silico/actions/runs/51706658474), on a fast runner; up to 102 s on a hosted Mac). **Both gave the same bytes on macOS arm64 as on x86-64 Linux,** on these 1,516 cases and on the 2,050 before them, in ten runs on each platform (for OndselSolver, two on the 1,516 and one on the last eight).
- **OndselSolver's own tests,** built as its CMake builds them and run on x86-64 Linux ([the run](https://github.com/trevin-lee/silico/actions/runs/51683865121)): 29 of 35 pass at the pin and 31 of 37 at the latest, and the same six fail with the rungs' patches and without (gears, an angle joint, a constant-velocity joint, a rack and screw, a planar one, and a piston). Those six are the only ones that write what they solved to a file and read it back, and by the source that's where they'd fail, so they say nothing of how it solves: a joint's kind is written as `typeid`'s name less a fixed 15 characters (`ASMTItem.cpp:42`, `ASMTJoint.cpp:40`), which fits Microsoft's compiler, and under Clang or GCC a hinge becomes `luteJointE`, which the reader doesn't know. That's read, not run. The flat rows by themselves change no byte of any pose in them; the other rungs change poses in 3 of the 35 and 4 of the 37.

What to make of the two, case by case, is docs/roadmap/m8-assembly.md's decision 7.

## 8. Building it, and determinism

If it's linked, which the plan's decision 7 keeps as the second choice:

- **No dependencies,** C++17 (the spike builds it as C++20 with the rest). Vendored as PlaneGCS is: `third_party/ondselsolver`, the pinned sources with a patch series and a `verify.sh`, compiled by `crates/silico-assembly/build.rs` with the flags `pixi run occt` leaves in `target/occt/recipe.env`, the libm shim linked straight into the worker, its imports checked by `third_party/occt/scripts/check-math-imports.sh`.
- **`NDEBUG` breaks its file reader.** The `.asmt` parser does ten of its reads inside `assert(readStringOffTop(…) == …)`, so a release build reads the wrong lines. The API FreeCAD and Silico build assemblies through isn't touched. Only its own test files need the parser.
- **It prints.** `System::logString` goes to `std::cout`, and so do each solve's times (*OS* `ASMTAssembly.cpp`, 1559). A worker talks over its own socket, so the prints are harmless but not free; the worker points `std::cout` at nothing. A `debug` flag writes `runPreDrag.asmt` and `dragging.log` into the current directory; it stays off.
- **It throws `SimulationStoppingError("To be implemented.")` in 268 places.** The joints of section 2 don't reach them.

| What could make two runs or two platforms differ | What it does |
|---|---|
| Items named by the clock (`Constraint.cpp`, 30; `Item.cpp`, 22) | The names are compared only in `needToRedoPosIC` (section 4), where two constraints made in one tick of the clock would count as one. `runPreDrag` doesn't call it, but the loop that puts dropped equations back (section 7) does, so with it they're named by a count |
| `sin`, `cos`, `atan2`, `pow`, `acos`, `log`: 78 calls | The platform's libm, unless the shim is linked. `DifferenceOperator.cpp` (23) takes factorials from `tgamma`, **which the shim lacks**: the import check caught it. It's reached by simulations, not by a solve. A patch replaces it with a product |
| Memory addresses | None order anything: sparse rows are `std::map<size_t, double>`; the `unordered_set<Symsptr>` of `Symbolic.cpp` are searched, not walked |
| `std::sort` by name, `std::partition` of limits | Both unstable, so equal names, and limits, are ordered by the standard library: the recipe's libc++ on both platforms. Silico gives every item its own name |
| FreeCAD's `unordered_map` of parts, keyed by pointer | FreeCAD's own; the solver sorts parts and joints by name before it solves (*OS* `ASMTAssembly.cpp`, 1227–1245) |
| Threads, random numbers | None |

## 9. FreeCAD's fixes, and what each means here

By behavior, each up to 1.1.3 unless it says main. *Moot* where Silico has nothing the fault could be in.

| Fix | What was wrong | Here |
|---|---|---|
| `f67b854aad` (2025-09-29) | A joint whose limits were broken failed its solve; `runKINEMATIC` became `runPreDrag`, which ignores limits. *OS* `8971c3f` (after the pin) is the other half, *Limits are for dragging only* | A static solve that breaks a limit must say so. The core checks limits itself |
| `3b6cb37dd9` (2025-03-22) | A joint in error broke the whole solve | It's left out and is an error of the assembly, never silent |
| `56051b83bc` (2024-05-06, #12752), `facfbeb47e` (2025-07-18, #22538) | A joint from a part to itself crashed the solver (section 7 shows how), and then one between two parts bundled as one | Refused at the gate; inside a bundle the core judges it itself, and one that doesn't hold there is an error |
| `5349d08abe` (2024-05-06, #12889) | Deleting a part left its joints, which crashed later | An instance isn't removed while a joint uses it |
| `4b3358a35b` (2024-08-30, #16154) | A joint on an element past the end of its shape crashed; since then it sits at the part's origin in silence | `reference_broken`, never an origin |
| `1213967c76` (2024-05-06, #12490) | A distance of 0 between two points has no direction: it's made a ball joint | The same, by the kind of joint, at the gate |
| `ebf528a653` (2024-12-09), *OS* `9171be6` | Gears and racks of radius 0 | Refused at the gate |
| `d5eacd7945` (2024-05-30) | A minimum over its maximum: swapped in the document | Refused at the gate, never swapped |
| `f111d46002` (2024-10-17) | Limits lost when a joint was edited | A round-trip test for every field |
| `6e090a2dad` (2025-10-14), `9ee1295842` (2025-11-27), main's `6e5ed685a4` | Negative lengths refused, then taken for racks and screws, then angles | Each field's sign stated in the design, once |
| `692101bd1b` (2025-08-31) | A distance joint swapped its two sides and left its placements behind | A joint's sides are never reordered in the document |
| `d13df26333` (2024-02-13), `5e14435e02` (2024-06-25), `cac8eb0859` (2024-12-20), `6282dd48bb` (2025-10-07), main's `7f87bfa793` | The pre-solve, added to keep the solver from a half-turned answer, then moved a part in a loop, the wrong part, or a part without what hangs from it | A solve starts from the stored poses exactly, and nothing is moved before it (section 11) |
| `b463846bea` (2024-06-10), `51feeb89f1` (#12887), `bf0146ca86` (#12457), `96ca8a43a6` (2025-10-06) | A solve, a changed offset, and a reversed distance each moved a grounded part; the check then had no tolerance and refused good steps | A grounded part isn't an unknown |
| `3e049b6420` (2024-05-06) | Drag steps threw | A drag step that fails keeps the last good poses, and says so |
| `b5a6a26166` (2024-05-06), `bdfcb6bfb2` (2024-09-30) | Drags solved from scratch, and large ones lagged: fixed parts are bundled into one body | Bundle before every solve, static ones too |
| `a049641771` (2024-11-18) | A drag step failed half the time: it held solver parts made for the last build | A drag session owns its solver assembly from begin to end |
| `8913e3ffdc`, main's `beaa53bc7d` | Grounded parts could be dragged | Not draggable, as SolidWorks' |
| `092ae3f8ea` (2025-11-18), main's `16dd3cc01f` | Dragging parts not joined to ground: a crash, then not solved at all | An island solves among itself, one of its parts held |
| `d8640019e5` (2025-09-10), main's `fc49048a0a` | Simulations with limits crashed; a formula's value at 0 moved the start | Simulations are out |
| `e141cb7a49` (2025-07-25, #19319), main's `3b75dafedb` | Solving inside recompute inside solving, without end | Moot: a rebuild is a graph, walked once |
| `3ac3be68cf` (2026-01-26, #25513), `80935791fd` | A joint referring to a part, which refers to its assembly, made a cycle; joints were always touched | Moot, the same |
| `03af502347`, `529aae0238`, `f1cd83687b`, `377d3a8d6b`, `ff1bde69fc`, main's `51e328b5c3`, `195dee47b5` | Sub-assemblies: placements lost, crashes on rigid and flexible, the wrong part grounded, a parent not refreshed | Rigid sub-assemblies only at first, solved as their own file's; a changed file re-solves what holds it |
| `7c2a95bb0d` (#13958), `a67080a777`, `456bc178c6`, `3481b111d1` | Where a joint sits on a cone, a datum axis, a local coordinate system | A table of elements in the design, a test for each |
| main's `20bf91c2ab`, `f65dda922f`, `b54c6dbe62` | Everything wrong once the assembly itself had a placement | An assembly has no placement; its instances in a parent do |
| main's `4deb889057` (#26090), `67103b19c9` | A mirrored link had no placement to move; a link array's elements, and suppressed ones, were left out or solved | An instance is a part and a rigid pose, never mirrored; a suppressed one isn't solved, nor are its joints |
| main's `2baf36ceec` (2026-08-16) | Placements that weren't finite were written to the document | Every reply checked finite before the core reads it |
| main's `b13dc13b35`, `bb6832897a` | Freedom counted wrong with bundles, and reported at all | The core counts it (section 11) |
| main's `2372eb1c4f`, `c1df66bce9`, *OS* `55963ab`, `3afcb30` | Racks, pinions, and coaxial gears off by a sign or a start angle | Those joints come after the first milestone |

**OndselSolver after the pin** (to `4be80ee`): limits kept while others are solved (`6e986f5`), limits for dragging only (`8971c3f`), coaxial gears (`3afcb30`), two off-by-one indexes in its matrices (`9e8a885`, `a90709d`), a `noop` in `postSolve` (`9992565`), and build fixes. None touches the conflicts, the null pointer, or the convergence test above.

## 10. Tests to port

- **`TestCore.test_find_placement`** (`AssemblyTests/TestCore.py`, 134–183): a box of 2 × 3 × 7, itself placed and turned. With nothing picked, the part's origin and no turn. Its *Face6* at *Vertex7* gives origin (2, 3, 7) and no turn; *Edge8* at *Vertex8*, origin (2, 3, 0), turned (0, −90, 270); *Vertex3* alone, (0, 3, 7); *Face2* alone, (2, 1.5, 3.5), turned (0, −90, 180). The z axes and the origins are to be met, but for *Face2* alone, whose origin is its middle there and the part's origin projected onto it here, (2, 0, 0); the x axes are OCCT's choice, which Silico states instead (section 11).
- **`TestCore.test_solve_assembly`** (185–215): two 10 mm boxes, one grounded at (40, 50, 60) turned (45, 55, 65) in yaw, pitch, and roll, fixed together at the same corner of the same face, the other starting elsewhere: they end together, to 1e-6.
- The other four of `TestCore` make an assembly, a joint group, a joint, and a grounded joint, and check their types; the two of `TestCommandInsertLink.py` test the dialog; the C++ test is empty. Nothing to port.
- **On main:** a grounded joint toggled (#28440), a sub-assembly kept in step, link arrays and suppressed elements (`67103b19c9`), a rack and pinion's start on a slider (#17563). For when those are built.
- **OndselSolver's own tests assert nothing** (`EXPECT_TRUE(true)` after each run of an `.asmt` file, `tests/test.cpp`). Its recorded drags of a backhoe (`testapp/draggingBackhoe1.log` to `3`) are useful input: the spike replays them for determinism.
- **From the spike:** section 7's hand-worked mechanisms are the solver's first tests, each with its closed form, and its random cases a list to do no worse on.

## 11. What Silico does otherwise, and why

- **Its own word on whether a solve holds.** The core works out each joint's error from the poses, in its own arithmetic, and a joint that doesn't hold is an error naming it and how far off it is, as SolidWorks says it. The solver's word is never taken for it.
- **Degrees of freedom, redundancy, and conflicts are the core's,** from the rank of the joints' gradients at the solved poses: 6 for each body less the rank. FreeCAD 1.1.3 has none, and main's counts redundant constraints as real.
- **A limit broken by a static solve is said.** FreeCAD's and SolidWorks' differ here: FreeCAD ignores limits until a drag, SolidWorks' limit mates hold always.
- **No placement written behind the user's back:** no pre-solve and no 10° nudge; a joint's sides, and a limit's ends, aren't swapped. A start where a joint's gradient is nothing is the solver's to leave, the same way every time.
- **Joints say which way they face.** z along z, or turned by a side's `reversed`, in the document and checked after every solve, since OndselSolver's equations hold both ways (section 2).
- **A joint's axes are stated.** z from the element, and for an edge or an axis which of its two ways from a stored direction, since OCCT's sign can turn over with an edit upstream; x from a stored direction too, as a face sketch's is, not OCCT's choice. No joint sits silently on a face's centre of gravity.
- **References are Silico's stable names,** and a broken one fails the assembly, naming candidates. Never left out in silence, never re-pointed (docs/ux/solidworks.md §9, *Auto Repair*).
- **Islands solve.** Parts joined to each other but not to ground are solved among themselves.
- **Not taken:** simulations and dynamics, flexible sub-assemblies, bills of materials, exploded views, and the `.asmt` export, at first (the plan's scope decision).

## 12. Left to the plan

Where an assembly lives, how it refers to files, how a joint names its two sides, joints against mates, what over-constraint is, what's stored of a solve, and whether to use OndselSolver at all, given section 7: docs/roadmap/m8-assembly.md, *Decisions*.
