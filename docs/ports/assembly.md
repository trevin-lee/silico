# Assembly

Parts placed against each other by joints, solved by OndselSolver in a worker: the study behind docs/roadmap/m8-assembly.md, a plan proposed and not yet scheduled. OndselSolver is linked, not ported (CLAUDE.md); everything around it (instances, joints, where a joint sits on a part, what a solve means, what's reported) is ported as behavior.

## Sources

- **FreeCAD 1.1.3** (tag `145529fe74`, 2026-07-25), the oracle's release: `src/Mod/Assembly`, read with `git show 1.1.3:…`. Paths below are relative to it, and line numbers are 1.1.3's.
- **OndselSolver** (LGPL-2.1, C++17, no dependencies): a submodule of FreeCAD at `src/3rdParty/OndselSolver`, pinned by 1.1.3 to [`30e9b64e`](https://github.com/FreeCAD/OndselSolver/commit/30e9b64e8bf881d438d4b88834f9ba3674865418) (2025-08-31). Paths marked *OS* are relative to its `OndselSolver/`. 656 files, 27,000 lines of `.cpp`. Its theory is in github.com/Ondsel-Development/MbDTheory.
- **FreeCAD's main** at `876271d660` (2026-10-07) and **OndselSolver's** at `4be80ee` (2026-09-19), for what changed after 1.1.3.
- **The spike** (section 7): OndselSolver built with Silico's recipe on GitHub's hosted runners, on mechanisms worked by hand, and the same mechanisms in FreeCAD 1.1.3 itself.
- What SolidWorks and Fusion do is in docs/ux/solidworks.md and docs/ux/fusion.md, from the plan's PR.

**Main is not 1.1.3.** The module is young and moving: 1.1.3 reports no degrees of freedom, conflicts, or redundant joints at all (section 5), and main reports the first and last since `bb6832897a` (2026-01-22). This note says where main differs.

## The layers

| FreeCAD | What it does | Silico |
|---|---|---|
| `src/3rdParty/OndselSolver` | Positions rigid bodies so joints hold (Newton on Lagrange multipliers), drags, runs kinematics and dynamics | **Linked** in a `silico-assembly` worker |
| `App/AssemblyObject.cpp` (2,050 lines) | Builds a throwaway solver assembly from the joints on every solve; grounding, connectivity, drags, limits, simulation; writes placements back | The core (which bodies, which joints, in what order), and the worker's bridge |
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
| Angle | `ASMTAngleJoint`, or parallel at 0 mod 360° | 1, or 2 | cos of the angle between z axes; the angle's sign is dropped (`fabs`, 1132) |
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
| Cylinder, cylinder | revolute–cylindrical | plus both radii |
| Cylinder, sphere; torus, sphere | cylindrical–spherical | plus the radii |
| Sphere, sphere; point, sphere | sphere–sphere | plus the radii |
| Point, plane; point, curve | point in plane | as given |
| Point, cylinder; point, line | cylindrical–spherical | plus the radius |
| Line, plane | line in plane | as given |
| Anything else (a cone, a spline) | planar | as given |

So a distance of 0 between a plane and a cylinder is tangency, and one between two cylinders is two outsides touching; there's no inside contact but by a negative distance. The last row is a silent fallback: a cone's distance is a plane's.

**What the solver holds isn't always what the name says:**

- *Parallel* and *revolute* zero two direction cosines, so z axes that point opposite ways hold as well as z axes that point the same way.
- *Fixed* and *slider* zero cosines too (`x·y`, `x·z`, `y·z` products), so *fixed* holds at four orientations: the one meant, and half a turn about each axis. Nothing in the solver tells them apart; the start does.
- *Perpendicular* and *angle* have a zero gradient where the z axes are parallel.

FreeCAD's answers are all before the solve, where a joint is made or edited:

- **Pre-solve** (`matchJCS`, `JointObject.py`, 918–980): for Fixed, Revolute, Cylindrical, Slider, and Ball, whichever part isn't connected to ground without this joint is moved, with everything downstream of it, so the two systems coincide, or coincide turned half about x if that's nearer. If both are connected nothing moves. *Reverse* does the same the other way round.
- **Never parallel** (`preventParallel`, 992–1035): for Angle and Perpendicular, a part whose z axis is parallel to the other's is turned 10° about its x axis first ("Angle and perpendicular joints in the solver cannot handle the situation where both JCS are Parallel").

Both write placements the user didn't ask for, and neither runs when a file is edited or merged.

## 3. Where a joint sits on a part

`findPlacement` (`UtilsAssembly.py`, 986–1124) takes the element and the point:

| Element | Origin, the point being the element itself | Origin, with a vertex or edge | z axis | x axis |
|---|---|---|---|---|
| Vertex | the vertex | | the part's z | the part's x |
| Circular edge | its centre | the vertex | the circle's axis | OCCT's own for the circle |
| Straight edge | its middle | the vertex | along the edge, to 10 decimals | OCCT's `gp_Ax2` rule from the normal |
| Planar face | its centre of gravity | the vertex, or a circular edge's centre | the plane's normal | the surface's own |
| Cylinder | the axis's point nearest its centre of gravity | the same | the axis | the surface's own |
| Sphere, torus; cone | the centre; the apex | the same | the surface's | the surface's own |
| Anything else | the centre of gravity | the same | the identity | the identity |

- **The point is the one nearest the pointer** when the element was clicked (`findElementClosestVertex`, 460–580): its vertices, arc centres, line middles, or centre.
- **A planar face's centre of gravity moves** when any hole or boss changes the face, and every joint placed there moves its part with it, in silence. SolidWorks' coincident takes the plane alone, which has no such point.
- **The x axis is OCCT's:** the parametrization's, or `gp_Ax2`'s choice from the normal, so *fixed* and *slider*, which use x, turn a part by whichever axis OCCT's construction of that face happened to choose.
- **An "Edge" as the point of a face is numbered within the face,** not the object (1073–1088), unlike every other reference.
- **References go through FreeCAD's element names.** A reference that no longer resolves becomes `?Face6`, `execute` raises *Broken link* (816–836), and `getJoints` leaves out a joint in error (652): the assembly solves on without it, and the part it held is free. Its message is on the joint alone.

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
- **Convergence is by the step alone** (`NewtonRaphson::isConvergedToNumericalLimit`): it compares a step's norm with itself (`dxNormIterNoOld = dxNorms->at(iterNo)`) and takes `iterNo / iterMax` in integers, so what it does is stop at the fourth step under 1e-2, or at a step under 2.2e-16. The constraints' own errors aren't read.
- `solve` called `runKINEMATIC` until `f67b854aad` (2025-09-29), which solves again with the dropped rows put back until the same set drops twice (`needToRedoPosIC`, *OS* `SystemSolver.cpp`, 105–142); it was changed to `runPreDrag`, which doesn't, for errors with limits.

## 5. What's reported

- **Degrees of freedom: none.** `lastDoF` is 6 × the number of components, grounded ones too, set at construction and before each solve (112, 142), and nothing subtracts from it.
- **Conflicting, redundant, partially redundant, malformed, and failed to converge: none.** The GUI's solver message has a line for each (`Gui/ViewProviderAssembly.cpp`, 1684–1750), and the flags they read are set false when the assembly is made (103–108) and never again: `3ce9452771`, "UI setup, App not implemented yet". So 1.1.3 always says *Under-constrained: 6n Degrees of Freedom*, for a solved assembly, a conflicting one, and a failed one alike.
- **On main** (`updateSolveStatus`, since `bb6832897a`), the freedom is 6 × (bodies + 1) less every constraint of every joint, those dropped as redundant included, so a door on two hinges reads −4; and a joint is redundant when any one of its constraints was dropped. The first solve's dropped rows are the whole test: a conflict is listed as a redundancy.
- **A joint left out** (broken, unconnected, bundled) is at most a console line.

## 6. Dragging

- `preDrag` (259–295) solves with `bundleFixed`: parts joined by fixed joints become one body with offsets (`getMbDData`, 1766–1811), and a joint between two parts of one bundle is ignored with a warning, "conflicting or redundant" (`isMbDJointValid`, 1743–1764: "The solver crash when fed such a bad joint"). Parts not connected to ground aren't dragged by the solver.
- **What the pointer moves** (`findDragMode`, `Gui/ViewProviderAssembly.cpp`, 892–1010) comes from the joint nearest ground: a revolute turns the part about its axis, a slider or cylindrical slides it, a ball turns it about its centre, a plane–plane distance moves it in the plane, a fixed one passes the drag upstream; with no joint, the part and everything downstream move freely and nothing is solved. Each move is the part's placement worked out from the drag's start (`tryMouseMove`, 468–619).
- `doDragStep` (297–347) writes the dragged parts' placements into the solver and runs one step: a solve from there with 1e6 on the dragged parts' origins and 1e3 on everything else (so its angle is asked for a thousand times more weakly), then, if a limit is broken, solves with the broken limits held one at a time (*OS* `PosICDragLimitNewtonRaphson.cpp`, 38–62). **Limits act in drag steps only.**
- A step that fails is tried again at a half, a quarter, an eighth, and a sixteenth of the way, and then every part is put back (*OS* `ASMTAssembly.cpp`, 1347–1420). FreeCAD isn't told. It refuses a step that moved a grounded part by more than 1e-7 (`validateNewPlacements`, 366–399; "It can happen that they flip"), and swallows any exception (344–346).
- `runPostDrag` builds and solves the solver's system once more, and FreeCAD doesn't read what it gives.
- **A simulation** (187–220) adds a motion to a joint, a formula of `time`, and runs `runKINEMATIC` over an interval; frames are read back one by one. `runKINEMATIC` swallows the solver's own stopping error (*OS* 1442–1451), so a simulation that stops early shows its frames and says nothing.
