# FEM: linear static stress, then modal

The port note for the simulation workspace, pulled forward from ROADMAP.md's Stage 3: what FreeCAD's Fem module does to analyse one solid body with CalculiX, for a first release of **linear static stress**, with **modal (frequency) analysis** next. It's one of the studies written ahead of the design. The solver (CalculiX itself), the mesher (Gmsh against Netgen), and the UX each have a study of their own, so this note says what FreeCAD asks of them and leaves what they answer to those. Nothing here is settled: section 9 lists the open questions with a recommendation for each, and the design doc settles them.

## Sources

- **FreeCAD 1.1.3** (tag `1.1.3`, `145529fe74`, the oracle's). Every path below is relative to `src/Mod/Fem/` at the tag, and every line number is that file's at the tag, unless it says otherwise. The first mention in a section gives the path; later ones the file's name.
- **FreeCAD's history** to main at `876271d660` (2026-10-04). A commit cited here is in 1.1.3 unless the text says it isn't.
- **CalculiX's manual**, version 2.7's HTML pages as MIT hosts them (`https://web.mit.edu/calculix_v2.7/CalculiX/ccx_2.7/doc/ccx/`, cited by page: `node190` is `*DLOAD`, `node196` `*EL FILE`, `node206` `*FREQUENCY`, `node226` `*NODE PRINT`). The solver study should check each against the version Silico pins. CalculiX's licence is the GPL, "either version 2 of the License, or (at your option) any later version" (`http://www.calculix.de/`), which AGPL-3.0-or-later is compatible with.
- **FreeCAD's own fixtures** (`femtest/data/`), read as text. Three statements below come from arithmetic on them (the averaging rule in 4.4, the load totals in 3.4, the rigid mode in 7.2). They were worked by small scripts over the stored `.inp`, `.dat`, and `.frd` files.
- **Hand calculations**, each shown with its formula.

**CalculiX wasn't run for this note.** What it does with a given deck, and with a singular one above all, is the solver study's to measure.

## 0. Scope

What FreeCAD's module also does, left out of the first two releases:

- **Other analyses in CalculiX:** buckling, coupled and uncoupled heat transfer, thermomechanical, 1D fluid networks, electrostatics, and geometric or material nonlinearity (`femsolver/calculix/write_step_equation.py:66-85`).
- **Other solvers:** Elmer, Mystran, Z88 (`femsolver/`).
- **Other elements:** beams, trusses, shells, membranes, and 2D plane-stress, plane-strain, and axisymmetric models (`write_mesh.py:41-64`).
- **Other loads and constraints:** contact, tie, rigid body, plane rotation, cyclic symmetry, transforms, springs, section prints, amplitudes, body heat sources, gears, pulleys, and bearings (`ObjectsFem.py`). Centrifugal load is the nearest to wanted, and the simplest to add later (3.6).
- **Reinforced concrete** (`femresult/resulttools.py:749-`), and VTK filters and plots over results.

What the first release takes: one body, one isotropic linear elastic material, quadratic tetrahedra, fixed supports, prescribed displacements, a force, a pressure, and gravity.

## 1. What an analysis is

An `Analysis` object is a group. Its members make up the problem, and nothing else does (`femtools/membertools.py`):

| Member | FreeCAD's object | What the solver takes from it |
|---|---|---|
| Solver | `Fem::SolverCcxTools` or `Fem::SolverCalculiX` (`ObjectsFem.py:913-924`, `:927-938`) | The analysis type, the step's time increments, the equation solver, the number of modes |
| Mesh | `Fem::FemMeshShapeBaseObjectPython`, by Gmsh or Netgen | Nodes and elements; the shape it was made from |
| Material | `makeMaterialSolid` (`ObjectsFem.py:473-485`; `femobjects/material_common.py:57-89`) | `YoungsModulus`, `PoissonRatio`, `Density`, as text with units; `References`, empty for the whole body |
| Supports | fixed, displacement | Node sets |
| Loads | force, pressure, self weight | Nodal forces, element face pressures, a body force |
| Results | `Fem::FemResultObjectPython`, one a frame or mode, made by the reader (4) | |

- **Suppressed members are left out** (`membertools.py:62-65`), and exactly one mesh must be left: none, or two, is an error (`:133-152`; `563ad9e0a6`, 2018-02-20).
- **Two run paths share one deck writer.** The toolbar's *Solver CalculiX* makes the older `SolverCcxTools` unless the preference `ResultAsPipeline` is on, which it isn't by default (`femcommands/commands.py:1075-1081`). So the path a user gets is `femtaskpanels/task_solver_ccxtools.py` over `femtools/ccxtools.py`. The newer one is `femsolver/calculix/calculixtools.py` over `femtools/objecttools.py`. They run ccx differently and read its results differently (4, 5). A third, `femsolver/calculix/solver.py` and `tasks.py`, still exists at 1.1.3; main has removed it (`617db3a2d4`, 2026-02-24).
- **References are links to a shape's sub-elements** (`Face6`), one list for each constraint, all of one kind for a force (`Gui/TaskFemConstraintForce.cpp:180-187`).

### Defaults worth knowing

| Property | Default | Where |
|---|---|---|
| Fixed | none to set: every translation held | `App/FemConstraintFixed.cpp:32-33` |
| Force | 0 N, along the first face's normal (3.4) | `App/FemConstraintForce.cpp:35-73` |
| Pressure | 0, pressing in; `Reversed` pulls | `App/FemConstraintPressure.cpp:32-50` |
| Displacement | each component free; 0 mm once held | `App/FemConstraintDisplacement.cpp:34-202` |
| Gravity | 9.80665 m/s² along (0, 0, −1) | `femobjects/constraint_selfweight.py:55-66`, `femtools/constants.py` |
| Modes | 10, between 0 Hz and 1 MHz | `femobjects/solver_calculix.py:79-105` |
| Element order | the property's default is 1st; the toolbar command sets 2nd, with curved midnodes | `femobjects/mesh_gmsh.py:108-115`; `commands.py:805-811` |

**The last row is a trap.** `ObjectsFem.makeMeshGmsh`, the scripted way, leaves the property's default, so an analysis built by script gets linear tetrahedra (C3D4), which are far too stiff in bending, unless the script asks for the 2nd order. FreeCAD's own cantilever example does it: it says `Tet10` and sets no order when it meshes for itself (`femexamples/ccx_cantilever_base_solid.py:95-97`). An agent is Silico's equal client, so Silico can't have a default that is right in the UI and wrong in the API.

## 2. The deck, exactly

One text file, `<mesh name>.inp` (`femsolver/calculix/writer.py:120-121`), written in this order (`writer.py:128-234`). Rows in brackets are written only when the analysis has the object.

| # | Block | Line | Writer |
|---|---|---|---|
| 1 | Nodes, elements, `Eall` | 143 | `write_mesh.py`, then `App/FemMesh.cpp`, `writeABAQUS` |
| 2 | Element sets for material and section | 146 | `write_femelement_matgeosets.py` |
| 3 | [Centrifugal element sets] | 152 | `write_constraint_centrif.py` |
| 4 | [Fixed node sets] | 158 | `write_constraint_fixed.py` |
| 5 | [Displacement node sets] | 160 | `write_constraint_displacement.py` |
| 6 | Physical constants and material | 176 | `write_femelement_material.py` |
| 7 | Sections | 178 | `write_femelement_geometry.py` |
| 8 | Step and procedure | 191 | `write_step_equation.py` |
| 9 | [Fixed boundary] | 194 | `write_constraint_fixed.py` |
| 10 | [Displacement boundary] | 198 | `write_constraint_displacement.py` |
| 11 | [Gravity], [centrifugal] | 200-201 | `write_constraint_selfweight.py`, `write_constraint_centrif.py` |
| 12 | [Force node loads] | 205 | `write_constraint_force.py` |
| 13 | [Pressure element face loads] | 206 | `write_constraint_pressure.py` |
| 14 | Output requests, end of step | 217-218 | `write_step_output.py`, `write_step_equation.py` |
| 15 | Footer | 221 | `write_footer.py` |

Each block opens with a blank line, a line of 59 asterisks, and a comment naming it, and each object's lines open with a `**` comment of its label (`femsolver/writerbase.py:146-206`). The optional `SplitInputWriter` puts each set in a file of its own behind `*INCLUDE` (`write_mesh.py:66-83`, `writerbase.py:173-178`). It has its own bug (6.1, `d553d50432`), and Silico has no use for it.

**A constraint's kind decides which analyses get it.** Fixed and displacement are written for all of them. Force, pressure, gravity, and centrifugal are written for buckling, static, and thermomechanical only (each module's `get_analysis_types`, checked at `writerbase.py:150-152`, `:188-190`), so **a frequency analysis drops its loads without a word**.

### 2.1 Units

CalculiX knows no units. FreeCAD writes millimetres, tonnes, seconds, and kelvins, and says so in the deck's footer (`writer.py:77-99`). The rest follows:

| Quantity | Written in | From FreeCAD's internal units |
|---|---|---|
| Length, displacement | mm | as is |
| Force | N | `Force.getValueAs("N")` |
| Stress, pressure, Young's modulus | MPa (N/mm²) | `getValueAs("MPa")` |
| Density | t/mm³ | `getValueAs("t/mm^3")`: 7,900 kg/m³ is `7.9E-09` |
| Acceleration | mm/s² | `getValueAs("mm/s^2")`: 9.80665 m/s² is `9806.65` |
| Frequency | Hz | CalculiX answers in cycles a time unit, so Hz |

By hand: 1 N = 1 kg·m/s² = 10⁻³ t × 10³ mm/s² = 1 t·mm/s², so N, mm, t, and s are consistent, and N/mm² is MPa.

**Numbers.** CalculiX reads a float in a field of 20 characters (Fortran `F20.0`), so FreeCAD writes `.13G` (13 significant digits) and marks the places it hasn't as a TODO (`writer.py:102-110`). Node coordinates are streamed at precision 13 for the same reason (`App/FemMesh.cpp:2041`; `1ca27a2f9d`, 2017-06-06, down from 15). For a solid, the places at 1.1.3 that still write a Python float's own text are the pressure (`write_constraint_pressure.py:63`), the displacements (`write_constraint_displacement.py:73-90`), and the step's times and frequency limits (`write_step_equation.py:111-128`). Such text can be 24 characters long (`-1.2345678901234567e-100`), over the field. Four separate bugs came from number formatting (6.1).

### 2.2 Mesh and node order

`write_mesh.py:37-38` asks for the elements of the highest dimension only, with no groups. For a solid that writes (`App/FemMesh.cpp:2065-2181`):

```
** Nodes
*Node, NSET=Nall
1, 0, 0, 0
...
** Volume elements
*Element, TYPE=C3D10, ELSET=Evolumes
1, 95, 98, 47, 196, 103, 197, 198, 200, 199, 201
...
** Define element set Eall
*ELSET, ELSET=Eall
Evolumes
```

Nodes are sorted by ID (`:2092-2097`). An element's line holds at most 16 entries, which only a hexahedron passes (`:2110-2126`).

**The permutation** (`:1877-1884`). FreeCAD keeps SMESH's node order, in which a tetrahedron's first three nodes run clockwise seen from the fourth, where CalculiX wants them the other way. Swapping the first two nodes turns it round, and the midnodes follow:

| Element | CalculiX type | Written, as FreeCAD's node numbers |
|---|---|---|
| tet4 | `C3D4` | N2, N1, N3, N4 |
| tet10 | `C3D10` | N2, N1, N3, N4, N5, N7, N6, N9, N8, N10 |

By hand, with SMESH's midnodes N5 = (1,2), N6 = (2,3), N7 = (3,1), N8 = (1,4), N9 = (2,4), N10 = (3,4), and CalculiX's corners c1 = N2, c2 = N1, c3 = N3, c4 = N4 and midnodes c5 = (c1,c2), c6 = (c2,c3), c7 = (c3,c1), c8 = (c1,c4), c9 = (c2,c4), c10 = (c3,c4):

| CalculiX | Between | FreeCAD's node |
|---|---|---|
| c5 | N2, N1 | N5 |
| c6 | N1, N3 | N7 |
| c7 | N3, N2 | N6 |
| c8 | N2, N4 | N9 |
| c9 | N1, N4 | N8 |
| c10 | N3, N4 | N10 |

which is the table's row. FreeCAD's test holds it on one element: nodes 1 to 4 at (6, 12, 18), (0, 0, 18), (12, 0, 18), (6, 6, 0) are written `1, 2, 1, 3, 4, 5, 7, 6, 9, 8, 10` (`femtest/app/test_mesh.py:213-245`, `femtest/data/mesh/tetra10_mesh.inp`). By hand its signed volume, in the written order, is (N1 − N2) · ((N3 − N2) × (N4 − N2)) / 6 = (6, 12, 0) · ((12, 0, 0) × (6, 6, −18)) / 6 = (6, 12, 0) · (0, 216, 72) / 6 = 432 mm³, positive, as CalculiX needs.

**This permutation is about SMESH's order, not Gmsh's or Netgen's.** Silico's comes from whichever mesher's order it reads, and its test is the same: every element's signed volume positive, and every midnode within its own two corners.

### 2.3 Sets, material, section

```
*ELSET,ELSET=<Material>Solid
Evolumes

** Physical constants for SI(mm) unit system with Kelvins
*PHYSICAL CONSTANTS, ABSOLUTE ZERO=0, STEFAN BOLTZMANN=5.670374419e-11

*MATERIAL, NAME=<Material>
*ELASTIC
210000,0.3
*DENSITY
7.9E-09
*EXPANSION, ZERO=0
0

*SOLID SECTION, ELSET=<Material>Solid, MATERIAL=<Material>
```

- The element set is the material object's name and `Solid` (`femmesh/meshsetsgetter.py:906-916`). A name past 80 characters falls back to a short form, and past that raises (`:948-966`).
- `*ELASTIC` is E in MPa and ν (`write_femelement_material.py:122-123`).
- `*DENSITY` is written only where something needs it: frequency, gravity, or centrifugal (`:38-50`, `:124-126`).
- `*EXPANSION` is always written for a static analysis, 0 if the material has no coefficient (`:96-109`, `:138-141`). It has no effect without a change of temperature, so Silico needs neither it nor the physical constants.
- The section line is `write_femelement_geometry.py:138-140`.

### 2.4 The step

Static (`write_step_equation.py:36-139`), at the defaults of `femobjects/solver_calculix.py:106-160`:

```
*STEP, INC=2000
*STATIC
1.0,1.0,1e-05,1.0
```

- The four numbers are the initial increment, the step's length, the least increment, and the greatest. At these the whole load goes on in one increment, which is all a linear step needs. They reached every static deck in `a98500cc05` (2025-08-30); before it the line was blank unless the user had asked for increments of their own.
- `SOLVER=PASTIX`, `PARDISO`, `SPOOLES`, `ITERATIVE SCALING`, or `ITERATIVE CHOLESKY` is added only when the user picks one (`:87-100`). Otherwise the build of ccx picks.
- `NLGEOM` only for a nonlinear analysis (`:38-47`).

Frequency:

```
*STEP
*FREQUENCY
10,0.0,1000000.0
```

- The count, the low limit, and the high one, or the count alone if both limits are 0 (`:117-128`; `2ea7a1fc6f`, `de9dbc453f`, 2017-06).
- **The count wins over the range.** The manual computes at most the count's modes (`node206`), so ten modes "between 0 and 1 MHz" are the lowest ten, and a range is complete only if fewer than the count came back.

### 2.5 Output

```
*NODE FILE
U
*EL FILE
S, E
** outputs --> dat file
** reaction forces for Constraint fixed
*NODE PRINT, NSET=<Fixed>, TOTALS=ONLY
RF

*OUTPUT, FREQUENCY=1
***********************************************************
*END STEP
```

- `U`, `S`, and `E` go to the `.frd`, one value a node (`write_step_output.py:43-64`).
- One reaction total for each fixed support, and one for each displacement with a held component, goes to the `.dat` (`:67-87`). A frequency analysis writes them too.
- No integration-point output, "as long as there is no reader for them" (`:133-139`), and **no error estimate** (`ERR`), which CalculiX can give (`node196`).

### 2.6 Footer

FreeCAD's version, `time.ctime()`, the document's file name, and the analysis's name, then the units text (`write_footer.py:33-48`). So the same analysis gives a different deck each second, and the tests have to filter those lines out (`femtest/app/support_utils.py:268-290`).

### 2.7 A whole deck, for one body

What the writers give for a body fixed on one face, with a force and a pressure, less FreeCAD's comments. The numbers are `box_static.inp`'s (`femtest/data/calculix/`), a 10 mm cube, except the `*STATIC` data line, which the stored file lacks (7.1):

```
*Node, NSET=Nall
1, 0, 0, 0
2, 0, 0, 10
...
*Element, TYPE=C3D10, ELSET=Evolumes
1, 95, 98, 47, 196, 103, 197, 198, 200, 199, 201
...
*ELSET, ELSET=Eall
Evolumes
*ELSET,ELSET=MechanicalMaterialSolid
Evolumes
*NSET,NSET=FemConstraintFixed
1,
2,
...
*PHYSICAL CONSTANTS, ABSOLUTE ZERO=0, STEFAN BOLTZMANN=5.670374419e-11
*MATERIAL, NAME=MechanicalMaterial
*ELASTIC
200000,0.3
*EXPANSION, ZERO=0
0
*SOLID SECTION, ELSET=MechanicalMaterialSolid, MATERIAL=MechanicalMaterial
*STEP, INC=2000
*STATIC
1.0,1.0,1e-05,1.0
*BOUNDARY
FemConstraintFixed,1
FemConstraintFixed,2
FemConstraintFixed,3
*CLOAD
2,3,-0
19,3,-833.3333333333
175,3,-1666.666666667
...
*DLOAD
3,P1,1000.0
6,P3,1000.0
...
*NODE FILE
U
*EL FILE
S, E
*NODE PRINT, NSET=FemConstraintFixed, TOTALS=ONLY
RF
*OUTPUT, FREQUENCY=1
*END STEP
```

## 3. Loads and supports

### 3.1 From a face to its nodes

FreeCAD's mesh doesn't know which face its boundary came from, so **it finds a face's nodes by distance** (`App/FemMesh.cpp`):

| Reference | Rule | Lines |
|---|---|---|
| Face | Inside the face's box grown by its tolerance, then `BRepExtrema_DistShapeShape` from the face less than `BRep_Tool::Tolerance(face)` | 625-678 |
| Edge | The same against the edge | 680-729 |
| Vertex | Within the vertex's tolerance, `<=` | 731-766 |
| Solid | The same as a face, within the shape's greatest tolerance | 572-623 |

- A mesh group made for the constraint is used first if there is one, matched by the name `<constraint>_…`, with no check that it still fits the shape: "what happens if a reference shape was changed but the mesh and the mesh groups were not created new !?!" (`femmesh/meshtools.py:38-59`, `:675-694`).
- The nodes are sorted and made unique "to be sure the order is the same on different runs" (`meshtools.py:56-59`; `7e01116206`, 2020-01-31).
- The loop runs on OpenMP threads, and lost and gained nodes at random until 2021 (`147f2a0b07`).
- **No nodes found is no error for a support.** `get_constraints_fixed_nodes` takes whatever comes back (`meshsetsgetter.py:176-186`), and the writer writes an `*NSET` with nothing in it (`write_constraint_fixed.py:70-72`).

The rule asks that a node lie on the face to about 1e-7 mm. That holds only where the mesher puts it there: a second-order node left on the chord of a curved face isn't within the tolerance, which is why FreeCAD turned `SecondOrderLinear` off ("on curved faces the constraint nodes will no longer found", `f4736e0dd5`, 2020-05-27).

### 3.2 From a face to its element faces

A pressure needs element faces, so FreeCAD marks which of each element's nodes are in the face's node set as bits, and matches masks (`meshtools.py:215-241`, `:319-349`). CalculiX's faces of a tetrahedron, by its own corners (`node190`): 1 is 1-2-3, 2 is 1-4-2, 3 is 2-4-3, 4 is 3-4-1. Through 2.2's permutation:

| Face | FreeCAD's corners | tet4 mask | tet10 mask, corners and midnodes |
|---|---|---|---|
| P1 | N1 N2 N3 | 7 | 119 = 2⁰ + 2¹ + 2² + 2⁴ + 2⁵ + 2⁶ |
| P2 | N1 N2 N4 | 11 | 411 = 2⁰ + 2¹ + 2³ + 2⁴ + 2⁷ + 2⁸ |
| P3 | N1 N3 N4 | 13 | 717 = 2⁰ + 2² + 2³ + 2⁶ + 2⁷ + 2⁹ |
| P4 | N2 N3 N4 | 14 | 814 = 2¹ + 2² + 2³ + 2⁵ + 2⁸ + 2⁹ |

Each worked by hand here, and each agrees. An element with two faces on one CAD face gets both, since every mask is tried.

The force's path uses an older rule when the mesh has no boundary triangles, `getccxVolumesByFace` (`FemMesh.cpp:487-570`, called at `meshtools.py:1123-1155`): an element counts if *exactly* three (tet4) or six (tet10) of its nodes are on the face, and it gives one face for each element. So an element with two triangles on one curved face has more than six and is **left out**, its load with it (`aae79ee558`, 2016-05-16, "for curved faces it is possible that a volume contributes more than one face", added a way round it).

*Inferred, not observed:* a triangle inside a tet4 mesh can have all three corners on a curved face, or on two faces of one reference, without being on the boundary. By node sets alone it would be loaded. A tet10's midnodes prevent it on a curved face, since an interior edge's midpoint isn't on the face.

### 3.3 Supports

- **Fixed:** the node set, then `<name>,1`, `<name>,2`, `<name>,3` under `*BOUNDARY` (`write_constraint_fixed.py:57-72`, `:97-101`). Tetrahedra have no rotations to hold.
- **Displacement:** `<name>,1,1,<mm>` for each component not free, in the global axes (`write_constraint_displacement.py:59-90`). A held 0 is a roller or a symmetry plane. A face at a slant needs a `*TRANSFORM`, which FreeCAD has as another object.
- `789353b52a` (2024-07-19, #14556) removed separate Fix and Free flags: a component is free, or it has a value.

### 3.4 Force

`Force` is **the total over every face the constraint names** (`meshtools.py:1035-1119`):

1. Sum the CAD areas of the faces (`:1046-1056`) and divide the force by it (`:1059`).
2. For each boundary triangle, give each node a share of the triangle's area (`:1189-1333`): a tria3's nodes A/3 each (`:1207-1223`); **a tria6's corners 0 and its midnodes A/3** (`:1250-1283`).
3. Add each node's shares over its triangles, times step 1's force an area (`:1076-1085`).
4. Write `node,dof,value` under `*CLOAD` for each component of the direction above 1e-15 (`write_constraint_force.py:45-72`). A corner's 0 is written too.

**Step 2, by hand.** The load consistent with the elements is ∫N dA. On a flat triangle, ∫L₁ dA = A/3, ∫L₁² dA = A/6, ∫L₁L₂ dA = A/12. A tria6's corner function is L₁(2L₁ − 1), so 2A/6 − A/3 = **0**; its midnode function is 4L₁L₂, so 4A/12 = **A/3**. FreeCAD is right, and equal shares to all six nodes would be wrong.

**On FreeCAD's fixture.** `box_static` puts 40,000 N on a 10 × 10 face meshed with 16 triangles of 6.25 mm², at 400 N/mm². A boundary midnode gets 6.25/3 × 400 = 833.33 N and an interior one, in two triangles, 1,666.67. The deck has 8 of the first and 20 of the second: 6,666.67 + 33,333.33 = 40,000 N. The cantilever's decks (`ccx_cantilever_faceload.inp`, `_nodeload.inp`, `_ele_hexa20.inp`) each sum to −9,000,000 N, their load.

**Where it's wrong: a curved face.** The triangles' area is four flat pieces through the midnodes (`:1269-1275`), and step 1 divides by the CAD face's area, so what's applied is the force times the ratio of the two. FreeCAD's own FIXME says the areas are exact only for straight sides (`:1192-1196`).

| Cylindrical face, axis-aligned triangle edges | Mesh area / CAD area, by hand | 1,000 N applies |
|---|---|---|
| 12 quadratic elements around | sin 7.5° / (7.5° in radians) = 0.99715 | 997.1 N |
| 12 linear elements around | sin 15° / (15° in radians) = 0.98862 | 988.6 N |

Gmsh's `MeshSizeFromCurvature` is 12 elements a turn in FreeCAD (`femobjects/mesh_gmsh.py:209-217`), so the first row is an ordinary case. The ratio is checked to 1%, so it passes **silently**, and the second only prints; the deck is written either way (`:1086-1092`, `:1102-1117`).

**The direction.** One vector for the whole constraint. With no `Direction` reference it's the normal at the middle of **the first face's parameters only**, "One face is enough..." (`App/FemConstraint.cpp:164-207`, `App/FemConstraintForce.cpp:131-141`). So a force on a cylinder is a uniform load along one normal of it, and on two faces it follows the first. A `Direction` may be a straight edge, a planar face, or a datum line or plane (`Gui/TaskFemConstraintForce.cpp:263-313`), and `Reversed` turns it round (`FemConstraintForce.cpp:106-130`). The face's normal is the outward one, so by default a force *pulls*, where a pressure pushes.

**1.1.3 also gets a referenced direction wrong when the reference moves.** It reads the edge or face from the object's own shape, without the placement of what holds it (`FemConstraint.cpp:525-569`), and only when the link itself is set, so a body turned or edited afterwards leaves the old vector in the deck. Main fixed both (`d23a4a1240`, 2026-04-19, not in 1.1.3). Silico works a direction out at each run, from the reference as the rebuild finds it.

**Edges and vertices.** An edge's nodes get L/6, 2L/3, L/6 of each quadratic segment, by chord lengths (`meshtools.py:981-1027`). A vertex's gets the force divided among the references. A vertex that isn't found prints a line and **its share is dropped** (`:754-785`; it used to crash, `1b2a9a9680`, 2020-01-07). Neither has a finite stress under it: a point or line load on a solid gives a stress that grows without limit as the mesh is refined.

### 3.5 Pressure

`<element>,P<face>,<MPa>` under `*DLOAD`, one line an element face (`write_constraint_pressure.py:47-64`). **Positive presses into the body**, as the manual has it: "for pressure loading the magnitude of the load is positive, for tension loading it is negative" (`node190`). `Reversed` negates it (`:55-58`). CalculiX integrates it over the curved element face, along its normal, so 3.4's area error isn't in it.

`Pressure` was a plain number in MPa until `6845cb66f8` (2023-10-03) made it a quantity, and files from before are scaled as they're read. The examples then needed units (`58ada81594`).

### 3.6 Gravity

`Eall,GRAV,9806.65,0,0,-1` under `*DLOAD` (`write_constraint_selfweight.py:45-62`): the magnitude and a unit direction, for every element, needing the density. It was three components that multiplied 9.81 until `9da842d884` (2024-01-19, #11652). A second one adds to the first.

Centrifugal, for later, is `<set>,CENTRIF,(2πf)²,` then a point and a direction of the axis (`write_constraint_centrif.py:75-108`).

## 4. Results

### 4.1 The `.frd`

Fixed columns of text, a value a 12-character field `E12.5`, so **six significant digits** (`feminout/importCcxFrdResults.py`):

| Block | How it's found | Values |
|---|---|---|
| Nodes | `2C` at columns 5-6; then lines with `-1` | x, y, z (`:389-398`) |
| Elements | `3C` | the inverse of 2.2's permutation (`:561-574`) |
| Mode, time | `PMODE`, `100CL` | the mode's number (`:640-645`), the frame's time or frequency (`:647-657`) |
| `DISP` | columns 6-9 | 3 (`:659-668`) |
| `STRESS` | columns 6-11 | xx, yy, zz, xy, **yz, zx**; FreeCAD keeps xz before yz, so it swaps the last two (`:670-685`) |
| `TOSTRAIN` | columns 6-13 | the same order (`:687-702`) |

- Some builds write `NAN(IND)`, "depending on c runtime lib and possibly locale", which is turned into `NAN` first (`:386-388`; `20623a7757`, 2025-12-29). A NaN is then let through as a value.
- The newer path's reader is C++ (`App/FemVTKTools.cpp:1067-1790`). It parses with `strtof`, in **single precision** (`:1171-1176`), and fills every node the block doesn't mention with **0** (`:1544-1558`).
- The handling of NaN has changed several times (6.3), and 1.1.3 still accepts the file.

### 4.2 The `.dat`, and reactions

`feminout/importCcxDatResults.py:69-96` reads one table, the eigenvalues: the mode from columns 1-7 and its frequency from 40-55.

**Reaction forces are asked for and never read.** The whole `.dat` becomes a text object in the document (`ccxtools.py:787-794`; the newer path's since `dc967cdb1c`, 2025-08-10). Four commits worked on asking for them (`c1d0c9854e`, `c883cd6ccd`, `c6697bbc78`, `9774cd5750`), and none on showing them.

Silico has to read them with care. The manual says `RF` is "the sum of the reaction forces, concentrated loads (\*CLOAD) and distributed loads (\*DLOAD) in the node" (`node226`). So a support's total is its reaction only when no load reaches its nodes. A pressure on a face next to the support does, as does gravity, always.

### 4.3 What's worked out from them

`femresult/resulttools.py`, for each node, from its stress in the `.frd`:

- **von Mises:** √(1.5 |s|² + 3 |τ|²), s the deviatoric normal stresses and τ the three shears (`:708-721`).
- **Principal stresses:** the eigenvalues of the tensor, sorted from the greatest, and the greatest shear, (σ₁ − σ₃)/2 (`:724-746`). The newer path writes that same half-difference under the name "Tresca Stress" (`femsolver/calculix/calculixtools.py:318-322`), where the Tresca equivalent is σ₁ − σ₃.
- **Statistics:** the least and greatest of each over the nodes (`:297-405`). There is no check of where, and no exclusion.

By hand on FreeCAD's test node (`femtest/app/test_result.py:61-71`), S = (−452.840, −194.075, −194.075, xy 61.1223, xz −26.0754, yz 6.92759e-5) MPa:

| | By hand | FreeCAD's expected value |
|---|---|---|
| von Mises | √(½(258.765² + 0 + 258.765²) + 3(61.1223² + 26.0754²)) = 283.20825 | 283.2082 |
| Principal | −323.4575 ± √(129.3825² + 61.1223² + 26.0754²) = −178.0075, −468.9075; and −194.0750 | −178.0076, −194.0749, −468.9075 |
| Greatest shear | 145.4500 | 145.4499 |

The hand values take yz as 0. With it in, the cubic's roots are −178.007579, −194.074950, and −468.907471, and the shear 145.449946, which are FreeCAD's to its last digit.

### 4.4 Averaging, and what it hides

`*EL FILE` stresses are "averaged at the nodal points" (`node196`). CalculiX's stresses live at integration points, four in a C3D10. FreeCAD's `box_static` fixture has both, the four points in its `.dat` and the nodes in its `.frd`, so the rule can be recovered:

1. In each element, extrapolate the four points' stresses linearly to its four corners.
2. Give each midnode the mean of its two corners.
3. At each node, take the plain mean over its elements, not weighted by volume.

That gives every nodal stress in the `.frd` **to within 0.025 MPa**, on a field of thousands.

| At node | von Mises of the mean tensor (the `.frd`) | von Mises in each of its elements |
|---|---|---|
| 1, a corner of the fixed face | 2,160.5 | 1,833.3 to 2,447.1 |
| 3, another | 2,162.1 | 1,838.9 to 2,452.8 |
| Greatest in the model | 2,203.5 | 2,452.8 |

What that hides:

- **The greatest stress.** The mean is 10% under the greatest element's here, and always where the stress is steepest, which is where it matters.
- **How good the mesh is.** The spread between elements at a node *is* the measure of it, and the mean is all that's kept. FreeCAD shows no spread and asks for no estimate.
- **Order.** von Mises is taken of the mean tensor, not as the mean of von Mises, and by convexity is never more than the mean of theirs, so opposing stresses in two elements cancel.
- **Singular corners.** The number above is at the corner of a clamped face, where linear elasticity has no finite answer and refining only raises it. FreeCAD reports it as the maximum.

### 4.5 Safety factor

**FreeCAD has none.** `YieldStrength` is in 97 of its 103 metal cards (`src/Mod/Material/Resources/Materials/Standard/Metal/`), and the Fem module reads it only for reinforced concrete (`femtools/checksanalysis.py:188-199`). What SolidWorks and Fusion show is the UX study's.

### 4.6 Modes

One result object a mode, named `EigenMode_<n>` (`importCcxFrdResults.py:145-158`), its frequency matched from the `.dat` by the mode's number (`ccxtools.py:779-785`; by the list's order until `a440262126`, 2016-05-21). A mode's displacement has no size of its own. CalculiX scales it, and its "stress" with it, so neither is a stress in MPa. FreeCAD computes von Mises over it all the same (7.2).

**Modes are shown as frames keyed by frequency, not by number,** and that can lose them. Each frequency is rounded to two decimals (`importCcxFrdResults.py:151-154`), and the pipeline refuses a set in which two are equal, "Values need to be unique" (`App/FemPostPipeline.cpp:607-611`). So two modes that round alike, as a square bar's bending pairs do and a free body's six near 0 can, stop the load.

## 5. Failures

| Case | What FreeCAD 1.1.3 does | What Silico must do |
|---|---|---|
| **ccx not found** | The preference's path, or the name `ccx` on the search path (`femsolver/settings.py:85-107`, `:224-248`; `ccxtools.py:392-467`); a message | A worker beside the executable, `worker_unavailable` naming where it looked, as every worker |
| **An old ccx** | 2.10 and before "creates broken output files" (`3dd1c9fb51`, 2017-08-02), found by running `ccx -v`; the panel then stops with a bare `raise` (`task_solver_ccxtools.py:275-286`) | One pinned build, no version question |
| **Threads** | The preference `AnalysisNumCPUs`, or whatever the machine has if it isn't set (`task_solver_ccxtools.py:387-388`). In the script path a preference of 1, its default, *also* means every processor, so one thread can't be asked for there (`ccxtools.py:476-484`) | One count, fixed and recorded (question 3) |
| **Folder** | Changes the whole program's directory to the deck's, since ccx limits a file name's length and must write there (`task_solver_ccxtools.py:381-396`) | The worker's own private directory, a fixed short name |
| **Prerequisites unmet** | Listed as one message, and the run refused (`ccxtools.py:576-588`). **The newer path works the message out and never looks at it** (`calculixtools.py:61-66`), still so on main | Each a structured error from the core, before any mesh |
| **Material values** | E = 0 refused; a negative E, or ν ≥ 0.5, not (`checksanalysis.py:128-136`). Density wanted for frequency and gravity (`:137-139`), but not for centrifugal, where the writer raises without it | E > 0, 0 ≤ ν < 0.5, ρ > 0 where needed, at the gate |
| **No support at all** | "Static analysis: No mechanical boundary conditions defined" (`:222-224`) | Refused (question 13) |
| **An unconstrained body** (one component held, or one edge) | **Nothing.** The module's source has no mention of a singular matrix, a zero pivot, or a rigid body motion. What comes back is whatever ccx makes of it | The core checks the supports against the six rigid motions and names the one left free, before the solve |
| **No load** | Allowed on purpose, "because an analysis without loads at all is a valid analysis too" (`:219-221`); a force of 0 prints a warning (`meshsetsgetter.py:337-338`) | Question 14 |
| **A support that finds no nodes** | Nothing (3.1) | Can't arise if each mesh facet carries its face; if one does, an error naming the face |
| **A load that finds none** | A force: a printed line (`meshtools.py:782-784`, `:1086-1092`). A pressure: nothing (`:1639-1680`) | The same |
| **Writer failure** | A flag, `femelement_count_test`, stops the run, but the class that sets it (`meshsetsgetter.py:508-509`) isn't the one that's read (`writerbase.py:105`, `writer.py:230`), so **it can't fire** | The deck is built whole or not at all |
| **ccx ends badly** | Script path: a nonzero exit is a failure (`ccxtools.py:607-612`). Stdout is searched, for two phrases, only after that or after text on stderr (`:547-567`). Text on stderr with exit 0 prints "failed with exit code 0" and loads the results, and an `*ERROR` with exit 0 and a quiet stderr is "finished without error". Newer path: the exit code alone (`femtools/objecttools.py:89-91`). **Default panel: the exit code isn't read at all, and after an `*ERROR` it still says "Loading result sets..." and loads the `.frd`** (`task_solver_ccxtools.py:246-296`) | Any of: exit code, a signal, `*ERROR` in the output, an incomplete file, is a failure, and nothing is read |
| **A crash** | The panel prints the process's error and stops, with nothing about the study (`task_solver_ccxtools.py:221-223`, `:257-258`) | A structured error, the worker replaced |
| **Nonpositive Jacobian** | The line `*ERROR in e_c3d: nonpositive jacobian` is looked for; the script path finds the elements and highlights their nodes (`ccxtools.py:674-727`; `36c9944199`, 2017-03-18); the panel says to run it the other way (`:204-210`) | Better before the solve: the core can evaluate each element's Jacobian when the mesh arrives. An error naming the CAD faces beside the elements, with their count |
| **No material on an element** | The same way (`ccxtools.py:619-672`) | Can't arise with one body, one material |
| **Mesh but no results in the `.frd`** | A warning, then **an empty result object** (`importCcxFrdResults.py:277-301`; `683fbffe4a`, 2020-01-10) | An error |
| **No nodes in the `.frd`** | A printed line, and `None`: "would it be better to raise an exception" (`:310-315`) | An error |
| **A stale `.frd`** | Nothing deletes the last run's before the next. The newer path clears the `.dat` and its VTK files only (`calculixtools.py:113-127`) | A fresh directory each time |
| **Reading fails** | "loading results failed", and the panel carries on (`task_solver_ccxtools.py:289-293`); "TODO: output an error message if there where problems reading the results" (`ccxtools.py:616`) | An error |
| **NaN in a result** | Kept, and passed through von Mises and the statistics (4.3) | An error: a finished linear solve has none |

The parts that rely on ccx's text come from ccx having ended normally after an `*ERROR` (`96f515748b`, 2018-10-24), and having returned 201 for a check that worked (`37a2cceab3`, 2019-01-04). Neither the exit code nor the text is enough alone.

## 6. Bug fixes, and what each teaches

### 6.1 The deck

| Commit | What was wrong | What Silico must hold |
|---|---|---|
| `73d8b31b55`, 2019-06-25 | A quad's area added its first triangle twice, "wrong for years" | Every load's nodal forces sum to the load, asserted in the core on each deck |
| `c73c6097bf`, 2021-07-13 | E was written with no decimals, so a soft material's fell to 0 | One number writer for the deck, its text read back to the same value |
| `7a07a61320`, 2024-03-13 (#12805) | A force was written as a float's own text. The issue shows ccx stop on `1.7302535485473438E-06`, which it read as `1.7302535485473438E-`, its first 20 characters | The same number writer everywhere, and a test at the field's edge. The pressure, the displacements, the times, and the frequency limits are still open to this at 1.1.3 (2.1) |
| `3f45205ea6`, 2021-07-14 | A beam's normal was written to six decimals, since `ab0965872e` (2020-06-03), and its small components were lost | The same |
| `f8d040f9fd`, 2021-08-02 | Direction components of 1e-17 were written as loads | An axis direction is exact in Silico: an integer-valued axis, not a normalised float |
| `1ca27a2f9d`, 2017-06-06 | The mesh's coordinates at 15 digits overran the same field | The narrowest case there is: `-1.234567890123e-102` is FreeCAD's (`test_mesh.py:160-193`) |
| `d553d50432`, 2017-01-21 | The split deck left node sets out when there was a displacement and no fixed support | Each support kind tested alone |
| `37d9757399`, 2021-09-03 | A refactoring sent the split deck's comments and headers to the wrong file | Golden decks, compared byte for byte (7.1) |
| `23d64fa7b7`, 2018-10-11 (0003629) | A non-ASCII document name broke the deck | No user text in a deck at all: its names are Silico's own, `load1`, `support1` |
| `9da842d884`, 2024-01-19 (#11652) | Gravity was a vector times a constant nobody could see | A magnitude and a direction |
| `703a1b52ff`, 2025-02-05 (#19375) | The expansion's reference temperature, added a week before (`e267508901`), was read from materials that had none | Every value the deck needs is known present before it's written |

### 6.2 Faces to nodes

| Commit | What was wrong | What Silico must hold |
|---|---|---|
| `147f2a0b07`, 2021-08-19 | Threads raced on a node's coordinates: "nodes were randomly added or removed" | Don't search: carry the face from the mesher (question 7) |
| `42987dac37`, 2018-03-19 | The box came from the face's triangulation, so nodes near a curved face's bulge were missed | The same |
| `a8c31221ed`, 2017-12-08 | A solid's limit was its size over 10,000, so a large body took in its neighbours' nodes | The same |
| `aae79ee558`, 2016-05-16; `163de1d827`, `781bd43667`, `d20ea7ac90`, 2016 | Loads on solids with no boundary triangles, one element giving two faces | Boundary facets are what the mesher reports, each its own record |
| `894d79a57c`, `8b24da477a`, 2016-11-22 | Pressure faces found by a slow search, then by masks | Worked in 3.2 |
| `34cac07b43`, 2017-05-26 | A mesh group was found by the start of its name, so `Fixed` took `Fixed001`'s (loosened by `af9d1371b9`, 2016) | IDs compared whole |
| `7e01116206`, 2020-01-31 | Node sets came out in a different order each run | Sorted, invariant 5 |
| `f4736e0dd5`, 2020-05-27 | Straight-sided second-order elements left midnodes off the curved face, and the constraint missed them | Midnodes belong to a facet by record, not by where they are |
| `1b2a9a9680`, 2020-01-07 | A point not found crashed; now its load is dropped | A lost load is an error |
| `2d6aa10b69`, 2020-03-01; `45aef7b028`, 2020-04-19 | Picking a face's nodes out of an element was off by one, then used a list never set | The table from an element's faces to its nodes is data, tested whole |
| `96cc00b74e`, 2024-11-14 (#17570) | The one with no references takes the elements left over, and there were none | One body, one material at first |

### 6.3 Results

| Commit | What was wrong | What Silico must hold |
|---|---|---|
| `82d92280af`, 2019-01-18 (#2873); `16435205d4`, 2019-01-14 (#3617); `6c60f60a05`, 2018; `43061bc8ad`, 2019-07-02 | Gaps in the node numbers put values on the wrong nodes, or left unused points at 0, which then showed as the least value | Number nodes 1 to n with none unused; every node must have a value |
| `3fb053266b`, 2017-06-26 | A frame was closed once it had displacements and stresses, before its strains were read | A frame ends where the format says it does, not when enough has been found |
| `3af54a7dda`, `166eee5eed`, 2022-06-13, fixed by `c1946884d8`, 2022-07-24 (#7242) | A late fix lost every principal stress | |
| `4dff5bb403`, 2019-07-02 | Principals were missing when a `.frd` was opened alone | |
| `5fc337baf5`, 2018-09-26 | Only the displacements followed the display units, the rest stayed in SI | One unit system inside, converted once at the display |
| `07e7c2ef87`, 2018-12-20; `fd5df98b6a`, 2019-07-02; `c5c38a4a12`, 2025-04-25 (#20933); `20623a7757`, 2025-12-29 | NaN in the values, the step time, and the frame's name, by platform | Refuse a non-finite value in one place |
| `683fbffe4a`, 2020-01-10 | A mesh with no results raised; now it makes an empty result | An error |
| `a440262126`, 2016-05-21 | Modes matched their frequencies by position; frequency was refused without a support | By number; and a free body has modes (question 17) |

### 6.4 Running it

`56db51867c` and `37a2cceab3` (2019-01-04) and `96f515748b` (2018-10-24) are the exit code and `*ERROR` (5). `9d13a1ab89` (2018-12-20) stopped ccx running on a deck that failed to write, by the flag that no longer works (5). `1f2cdbc046` (2024-10-14, #14855) cleared the last failure's highlighted nodes. `d871555fef` (2018-06-05), `4ee1bbcabe` (2016-08-11), and `da104f63b7` (2022-07-17) are about finding the program. `583dd38e08` (2025-09-04, #23539) made PaStiX's mixed precision an option, off by default (`femobjects/solver_calculix.py:326-333`): **the equation solver is part of the answer**, not a detail of speed.

### 6.5 On main, after 1.1.3

`dfd12785bb` (2026-04-28) writes a prescribed rotation in radians, where 1.1.3 writes degrees; `f9358a3b78` (2026-03-31) rewrites the face masks; `0e20dfc924` (2026-04-07) reports mesh errors better. 3.2's masks hold against its new table. The one that changes a solid's answer is `d23a4a1240` (2026-04-19), the force's direction (3.4).

## 7. Tests to port, and their answers by hand

### 7.1 How FreeCAD tests this, and what that's worth

`femtest/app/test_ccxtools.py` has 32 analyses. **None runs ccx.** Each writes a deck and compares it with a stored one, two return before they start (`:222-229`, `:239-246`), and two also read a stored `.frd` (`:75-121`, `:391-441`).

**The comparison misses real differences.** It takes a diff with no context and walks its lines in pairs, comparing each pair as numbers with `zip` (`support_utils.py:179-257`), and a pair that parses to nothing, or to a shorter list, is equal. Run by itself on small inputs, it passes:

- a blank line against `1.0,1.0,1e-05,1.0`;
- `1,2` against `1,2,3`;
- one line added, or one lost, in the last change.

It has let one through: all 28 stored static decks have a blank line under `*STATIC` (`box_static.inp:498-500`), where the writer has written four numbers since `a98500cc05` (2025-08-30). So the stored decks are good for the mesh, the sets, and the loads, and not proof of the rest.

**Silico's decks are compared byte for byte,** and since the first thing to compare against is itself, the expected bytes for a small mesh are worked by hand.

### 7.2 An expected value to refuse

**`box_frequency` isn't an oracle.** Its deck has no `*BOUNDARY`, and its `.frd`'s first mode is at 0.0194 Hz: a free cube turning. Its displacements fit a rigid rotation (an antisymmetric gradient, strains under 0.003, up to 0.07 off in 695.6), and the 3,661.8 MPa von Mises the test expects of it is rounding noise on a rigid motion. The `.dat` beside it, 54,282 Hz, is of another run, with a face held.

### 7.3 The examples, by hand

`E`, `ν`, `ρ` in MPa and t/mm³; g is 9,806.65 mm/s².

| Example (`femexamples/`) | Set-up | By hand | Worth as an oracle |
|---|---|---|---|
| `ccx_pipe_pressure_2D` | rᵢ 30, rₒ 50, 1 MPa inside, plane strain, ν 0 | Lamé below: von Mises 2.7642 at the bore, the example's own "2.764" | **The best, taken in 3D (7.4)** |
| `ccx_cantilever_faceload`, `_nodeload`, `_ele_hexa20` | 8,000 × 1,000 × 1,000, E 210,000, ν 0.3, 9 MN down on the end | PL³/3EI = 87.771 mm, and shear PL/κGA = 1.049 (κ = 10(1+ν)/(12+11ν) = 0.8497): 88.820 mm. Mc/I = 432 MPa at the root, **216 MPa halfway** | Good for the tip and for halfway. Not at the root: the clamp's corners are singular. FreeCAD's stored values from its coarse mesh, 86.92 mm down and Sxx −452.8 MPa, are single nodes' (`femtest/app/test_result.py:61-71`, `:183-187`), both labelled "node 4", though one is at the loaded end and the other has a clamped node's stress |
| `ccx_cantilever_prescribeddisplacement` | The same, the end moved −250 mm | Reaction 250 × 9 MN / 87.771 = 25.635 MN; 25.332 with shear | Good for reactions, which FreeCAD never checks |
| `constraint_selfweight_cantilever` | 32,000 long, ρ 7.9e-9 | w = ρgA = 77.4725 N/mm; weight 2,479,121 N; tip wL⁴/8EI = 580.256, and shear 0.578: 580.83 mm; root wL²c/2I = 238.0 MPa | Good for the tip and the total reaction. The example's text says 576.8 mm and "around 235", from its mesh and the steel's grade |
| `frequency_beamsimple` | 3,000 × 100 × 50, E 200,000, ρ 7.9e-9, held along the bottom edge of each end (xyz, then yz) | Vertical, pinned: n²π/2L² · √(EI/ρA) = 12.675, 50.70, 114.1, 202.8 Hz. Sideways, clamped at x = 0 (the held edge runs along y) and pinned: 39.60, 128.3 Hz | The lowest few to about 1%, and their order |
| `elmer_nonguitutorial01_eigenvalue_of_elastic_beam` | 1,000 × 200 × 100, E 100,000, ρ 2.33e-9, both ends clamped | λ₁ = 4.7300: 673.4 and 1,346.8 Hz, both upper bounds for so short a beam | Use a slenderer one |
| `material_nl_platewithhole` | 400 × 200 × 10, hole ⌀100, 130 MPa | Net 260 MPa. Heywood, 2 + (1 − d/W)³ = 2.125: 552.5 MPa. Roark's polynomial, 3 − 3.13x + 3.66x² − 1.53x³ at x = d/W = 0.5, 2.15875: 561.3 | The example is nonlinear and gives no answer. The published factors differ by 1.6%, and the plate is short: to 5% only |
| `boxanalysis_static` | 10 mm cube, E 200,000, x = 0 fixed, 40,000 N along −z on the top, 1,000 MPa on x = 10 | Reactions 100,000 N along x and 40,000 N along z; mean σₓₓ −1,000 MPa | Good for the balance of forces, not for a stress |
| `constraint_centrif` | Rings at 100 Hz | Thin ring, ρω²r² = 31.6 MPa at r 100, ρ 8e-9 | Later |

### 7.4 What Silico should add

**A thick pipe in 3D, open at its ends** (Lamé). With a = pᵢrᵢ²/(rₒ² − rᵢ²): σθ = a(1 + rₒ²/r²), σᵣ = a(1 − rₒ²/r²), σ_z = 0, and a uniform axial strain −2νa/E. It is exact for any ν and any length. As a quarter, its two cut faces and one end each held along its own normal, it needs faces alone, as question 12 would have it. For rᵢ 30, rₒ 50, 1 MPa, E 210,000, ν 0.3: a = 0.5625;

| | By hand |
|---|---|
| σθ, σᵣ at the bore | 2.125, −1 MPa; von Mises √(2.125² + 1 + 2.125) = 2.76417 |
| σθ at the outside | 1.125 MPa |
| Radial movement at the bore, outside | 3.46429e-4 mm, 2.67857e-4 mm |
| Axial strain | −1.60714e-6 |

It tests a pressure's sign, element faces on a curved face, midnodes on the curve, von Mises, and the display's greatest value, and it has **no singular point**. Closed ends give 2.7063, and plane strain at ν 0.3 gives 2.7157, so the ends' condition must be stated.

**A patch test.** A bar 10 × 10 × 100 pulled at 100 MPa on one end, with the other end and two sides that meet each held along its own normal, all three square to an axis: σ = 100 everywhere, to rounding, and 100 × 100/210,000 = 0.047619 mm. C3D10 represents it exactly on any mesh, so any difference is a bug in the deck or the reader, not the mesh.

**The same bar, by three routes:** a force of 10,000 N, a pressure of −100 MPa, and a displacement of 0.047619 mm on the end must give one stress.

**A force on a cylinder's face,** its nodal forces summing to the force to rounding, not to 1% (3.4).

**A slender bar's axial modes.** Fixed at one end, L 1,000, E 210,000, ρ 7.9e-9: √(E/ρ)/4L = 1,288.95 Hz.

**An unconstrained body,** each of the six motions left free in turn, refused by name.

**The small ones that carry over as they are:** `test_mesh.py`'s tet4 and tet10 orders and number widths, and `test_result.py`'s node (4.3).

## 8. How it fits Silico

| Part | Where | Why |
|---|---|---|
| The study: material, supports, loads, mesh size | Document, core | Invariant 6: text, by stable names, checked by the gate |
| Meshing | A worker | The mesher is C++ (invariant 1). It gets the body's shape and sizes and returns nodes, elements, and **each boundary facet with its OCCT face's index** |
| Face index to stable name | Core | Invariant 2: a worker never names. The core has the body's element map already |
| Node and facet sets, loads on nodes, signs, units, the deck's text | Core | It's arithmetic on data the core holds, and golden tests need it as pure text |
| Checks before the solve: supports against the six motions, each element's Jacobian, values | Core | So an error names a face or a field, not a line of ccx's output |
| Running ccx | A worker | Invariant 1. It takes the deck's bytes and returns ccx's files and how it ended. It decides nothing |
| Reading `.frd` and `.dat`, checking they're whole, principal stresses, averages, reactions | Core | Invariants 2 and 9. The files come from outside, so the reader is written as every other parser of worker output is: no panics, every length checked |
| The errors | Core | ccx's words are the cause's evidence, never the message |
| Results | `.silico-cache/` | Invariant 6: rebuildable, never committed |
| Drawing them | The render worker and the app's viewport | As meshes are now, with a colour for each node |

**Invariant 3.** Everything above is a command first: make a study, add a load, run it, read its status, its results at a point or a face, its picture. An agent needs numbers more than colours: the greatest von Mises and where, by face name; reactions; the balance. FreeCAD's API and its UI give different meshes and different error handling (1, 5), which is the thing the invariant is there to stop.

**Invariant 5** is the hard one, and it starts with the mesh. The mesh is the solver's input, so a mesher that differs in a last bit, or in an element, between runs, thread counts, or platforms has broken it before ccx starts. The mesher study should measure that on both platforms. After it, three things in FreeCAD's arrangement stand against it: the deck holds the time (2.6); the thread count is the machine's (5); and the solver is whichever the build has, some in mixed precision (6.4). The first two are Silico's to fix. The rest turns on the solver study: whether ccx, built with the pinned compiler and one thread, gives the same bytes on macOS ARM and Linux x86. CalculiX is C and **Fortran**, and the recipe has no Fortran compiler, so its share of the recipe would be new. A further point in favour of comparing with a tolerance: `.frd` carries six digits, which hides last-bit differences most of the time and turns the rest into a changed sixth digit.

**Invariant 9.** The elements at fault are the *CAD* faces, by stable name, with a count of the mesh elements, never a list of 40,000 of them.

**Dangling references.** A load is on a face by name. After an upstream edit it's found again as a fillet's edge is, or it's `reference_broken` with candidates, and the study doesn't run. FreeCAD 1.1.3 keeps the element's mapped name beside `Face6` and follows it, warning of a "missing element reference" where it's lost (`src/App/PropertyLinks.cpp:416-560`), but the analysis still runs. For a shape with no element map, `Face6` moves to another face without a word.

## 9. Open questions, with a recommendation each

The design doc settles these.

1. **Where a study lives in the document.** (a) A block of its own beside `features`, as `parameters` is; (b) a feature in the timeline; (c) a file of its own. **Recommend (a).** A study makes no geometry, nothing downstream depends on it, and it reads the finished body, so a place in the timeline means nothing. A separate file breaks its references each time the part is renamed.
2. **Which results are saved.** **Recommend none in the document**: results in the cache, keyed as a step is, by the body's key, the study, and the identities of the mesher and solver. A result whose key no longer matches is out of date and shown as such. A stored summary, checked as a fingerprint is, is worth having once question 3 is answered, and not before.
3. **Bit-identity, of the mesh and of the solve.** For each: (a) it joins invariant 5, in the recipe, with a reference file on both platforms; (b) it's declared outside it, as the render worker is, its numbers never saved. **Recommend aiming at (a) for both, with one thread, one equation solver, and pinned builds, and shipping each as (b) until its reference passes on both platforms.** The mesh comes first: a solve can't repeat on a mesh that doesn't. Either way ARCHITECTURE.md has to say which, and that's the maintainer's to agree.
4. **How ccx runs.** (a) A Silico worker that starts the ccx program in a private directory; (b) ccx linked into a worker as PlaneGCS is. **Recommend (a)**: ccx is a program that reads and writes files and ends the process with a code of its own (201, `37a2cceab3`), so linking it gains little. The worker still handles time limits, cancelling, and logging, and **stopping the worker must stop ccx with it**: it's a process of its own, which a killed parent leaves running.
5. **The deck.** **Recommend** the core writes it, whole, with no time, no file names, no user text, one number format proved to fit 20 characters, sets named by Silico's IDs, and every list sorted; golden decks compared byte for byte; and the deck readable by the user and by agents, since it's what an expert checks first.
6. **Elements.** **Recommend C3D10 only, with midnodes on the curved surface, and no first-order choice.** A tet4 stress is wrong in the way that looks right. An element whose Jacobian isn't positive is the case to handle: straighten its midnodes and say how many, or refuse. The mesher study should say how often it happens.
7. **Faces to facets.** **Recommend** the mesher reports each boundary facet's face, and **no search by distance anywhere**. Of FreeCAD's fixes, 6.2's whole table is the cost of the search. This is a requirement on the mesher: the study should check that Gmsh and Netgen each give it.
8. **A force's total.** **Recommend** ∫N dA over the facets as they are, curved, by a fixed quadrature rule, then scaled so the nodal forces sum to exactly the force the user typed. The total is over all the faces named, as FreeCAD has it, and the field says so ("total"). Whether to offer the force for each face as well is the UX study's to raise.
9. **A force's direction.** **Recommend it always be given**: a global axis, a planar face's normal, or a straight edge, each by stable name. "Normal to the face" is allowed only when every face named is planar and parallel, and otherwise refused with *use a pressure*. Never "the first face's".
10. **Pressure.** **Recommend** positive pressing in, negative pulling, in MPa, with no `Reversed` beside a sign.
11. **Supports in the first release.** **Recommend** fixed faces, and faces with any of x, y, z held at a value, 0 by default, in the global axes. That gives symmetry and rollers on faces square to an axis, which 7.4's pipe needs. "Held along its own normal", for a slanted or a cylindrical face, next, and only with an answer for its reactions: it needs `*TRANSFORM`, and the manual says forces at a node held in local coordinates "are not correctly delivered upon using the RF key" (`node226`). So neither the reaction nor question 18's balance could be shown for one as FreeCAD asks for them.
12. **What a load or a support may be on.** **Recommend faces only.** A force on an edge or a point, or a support there, has no finite stress beneath it, and the number reported would be the mesh's size. FreeCAD allows both, with no warning.
13. **Too few supports.** **Recommend the core refuse before the solve.** For each held component e at node r, the row (e, r × e); six independent rows are needed. Take the rank about the body's centre with lengths scaled by its size, from the exact set of held directions. The error says which motion is free ("can slide along x", "can turn about z"), which FreeCAD, and ccx for all this note knows, never says. No automatic soft springs: an answer that depends on a spring nobody asked for isn't exact.
14. **A static study with no load.** **Recommend refusing it,** as Silico refuses a feature that does nothing. A prescribed displacement other than 0 is a load. FreeCAD allows it deliberately.
15. **Which stress is shown.** (a) ccx's nodal mean; (b) each element's own, extrapolated; (c) both. **Recommend (c)**: contours drawn from the mean, since that's what others show and compare, the greatest value reported *with* the unaveraged one beside it, and their spread as the measure of the mesh. It needs integration-point stresses (`*EL PRINT`), more output, or the `ERR` estimate. Work the averages out in the core, so what's shown is Silico's own rule and not one inferred. The greatest stress at an edge of a fixed face should carry a warning that it's likely singular.
16. **Safety factor.** **Recommend** yield/von Mises, least over the body, shown only if the material gives a yield strength, and never a default one. For a brittle or printed material it's the wrong criterion, so it says *yield*.
17. **Modal.** **Recommend** supports optional. Six modes near 0 are then expected and labelled as rigid motions, and fewer than six rigid motions held is a note, not an error. Ask for a count, not a range (2.4), and key each mode by its number, since equal frequencies are ordinary (4.6). Show a mode's shape and frequency and **no stress**, nor any size in mm. Say that the study's loads don't act, where FreeCAD drops them silently.
18. **Reactions.** **Recommend** showing them, from the equilibrium the core can check: each support's `RF` less every load on that support's nodes, which is the nodal forces the core wrote and the shares of pressure and gravity that ccx works out itself, and the core would have to as well. The solver study may find a way of asking that avoids the overlap. Then the sum of reactions and loads must be 0 to a stated tolerance, and a study that doesn't balance is an error. This holds for supports in the global axes only (question 11).
19. **When a result counts.** **Recommend** all of: exit code 0, no `*ERROR`, an `.frd` that ends as the format says, every node present once in every block, every value finite. Otherwise there's no result, and the last one isn't shown as if it were this one's.
20. **New kinds of number.** The document has lengths, angles, and proportions, each a fixed-point integer. **Recommend** the same for a force (N), a pressure or a modulus (MPa), a density (kg/m³), and an acceleration (m/s²), each at a millionth in an `i64`, which reaches 9.2 × 10¹² of each; and Poisson's ratio as a proportion. Each is then an expression's kind too, once M7's language has them.
21. **Materials.** (a) Numbers in the study; (b) a library in the core, a study naming one; (c) both, the numbers copied in. **Recommend (c)**: the document holds the values used, so a library's change never moves an old result, with the name for show. FreeCAD's cards are a source, but each has its own licence (most LGPL-2.0-or-later, some CC-BY) and its own author, so take values from a published standard and cite it.
22. **What one body means.** **Recommend** exactly one body, named by the study, with a clear refusal for two. Two bodies need contact or a bond, the largest thing FreeCAD's module has that this leaves out.

## 10. What wasn't checked

- **ccx's behaviour**, all of it: a singular system, an `*ERROR` and its exit code, the averaging rule in the pinned version, `RF`'s meaning there, and repeatability. The manual cited is 2.7's; FreeCAD's fixtures come from 2.11 and near it. The solver study has these.
- **The averaging rule was recovered from one fixture**, a cube of 129 elements. It should be proved again on Silico's build, with a second mesh.
- **What the older `getccxVolumesByFace` leaves out** (3.2) is read from the code, not seen in a run, and so is the interior-triangle case.
- **The UI**: how FreeCAD draws results was not read. The UX study covers what Silico should do.
- **FreeCAD wasn't run.** Every value called FreeCAD's is from its source or its stored fixtures.
