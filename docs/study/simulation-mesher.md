# Gmsh or Netgen: the mesher for the simulation workspace

A study for the simulation workspace, ahead of its design. CalculiX needs a mesh of second-order tetrahedra (ten nodes each, its C3D10), and Silico needs every facet of that mesh's skin to say which face of the solid it lies on, so a load on a named face reaches the right nodes after every rebuild. FreeCAD offers two meshers for this, Gmsh and Netgen. This note measures both on Silico's own shapes and recommends one. The design settles.

The solver, FreeCAD's module, and the workspace's UX (docs/study/simulation-ux.md) have notes of their own.

**What was compared.** Gmsh 4.15.2 and Netgen 6.2.2602, each in two builds:

- **stock**: conda-forge's packages;
- **the recipe's**: built from source by Silico's deterministic recipe (ARCHITECTURE.md, "Deterministic kernel"), against the OCCT 7.9.3 that Silico's kernel runs.

Everything ran on GitHub's hosted runners, `ubuntu-24.04` (x86-64, 4 CPUs) and `macos-15` (arm64, 3 CPUs). Section 9 has the runs and the method, section 10 what wasn't measured.

## In brief

TODO

## 1. Getting the shape in

### What each can read

| | Gmsh 4.15.2 | Netgen 6.2.2602 |
|---|---|---|
| Text B-rep | yes (`BRepTools::Read`) | yes |
| OCCT's binary B-rep, what Silico's kernel gives | **no reader for it** | yes, by a file named `.brep`: it tries text, then `BinTools` (`LoadOCC_BREP`, `libsrc/occ/occgeom.cpp`) |
| STEP | yes | yes |
| A `TopoDS_Shape` in its own process | yes, `importShapesNativePointer`, if both share one OCCT | yes, its `OCCGeometry` class takes one |
| How it numbers faces | as `TopExp_Explorer` meets them (`_multiBind`, `src/geo/GModelIO_OCC.cpp`) | the same (`OCCGeometry::BuildFMap`) |

### Which keeps the numbers

327 shapes went out through each form and back: 298 bodies rebuilt from Silico's own documents (the oracle's and the naming proofs', and the ones made for this study) and 29 solids from NIST's STEP files. A face counts as kept if the face at its number has the same kind of surface, area, and centre, to 10⁻⁶.

| Form | Every face at its number | The most a vertex moved |
|---|---|---|
| OCCT's binary, as the kernel gives it | 327 of 327 | 0, to the bit |
| Text B-rep | 327 of 327 | 5 × 10⁻¹² mm |
| STEP | 313 of 327 | renumbered, even on the bracket |

- **STEP loses faces' identity.** The count held every time, but in 14 of NIST's 29 files between 1 and 35 faces came back with another area or centre, at any number.
- **The kernel's own list is the reference.** On all 298 Silico bodies, the faces as the kernel worker's `describe` numbers them are the ones this study's checker counts, number for number.

### The face map, proved

11 shapes went in 11 ways (each mesher, both builds, each form it reads, and a pointer for Gmsh): 121 meshes asked for on each platform. The cone with an apex and the torus account for every refusal (section 5). On all 111 meshes from Linux and 112 from macOS:

- the skin is closed, each facet is the side of one tetrahedron, no face is empty, and no facet has a number outside the solid's;
- every facet's corners and middles lie on the surface of the face it's labelled with: to 10⁻¹⁰ mm on Silico's own shapes, and to 0.007 mm on NIST's, whose own edges stand that far off their faces;
- of about 430 facets taken evenly from each mesh, each one's middle was measured against every face of the kernel's own solid, and the nearest was the face it's labelled with, 97,100 times of 97,101. The odd one out came from conda-forge's Gmsh, through STEP;
- each face's facets add up to the kernel's area for it, to 0.04% on Silico's own shapes. The worst of NIST's is 12%, on a face much smaller than an element.

**The check can fail:** with faces 1 and 2 swapped, it caught all ten meshes it was tried on, on each platform.

**Names hold while numbers move.** The bracket is a pad, two pockets, and a fillet. Of the faces two of its stages share by name, 7 of 8 changed number between the pad and the second pocket, 2 of 10 between the pockets, and 10 of 10 between the first pocket and the fillet. Each stage's element map, read with the mesh's numbers, still gave each name its own face: the bracket's one side, for instance, is face 3 and then face 1, with 167 of Gmsh's facets and then 170.

**Take the binary B-rep, in a process that has Silico's OCCT.**

## 2. Mesh quality

TODO

## 3. Determinism

TODO

## 4. Sizing

Both take everything the design would ask for. The hole wall below is the bracket's 5.5 mm hole, its rim the circle where the wall meets the face; the default size is 2.75 mm. Lengths are of the facets' straight edges, mean, in mm.

| Asked for | Gmsh: flat face, wall, rim | Nodes | Netgen: flat face, wall, rim | Nodes |
|---|---|---|---|---|
| 2.75 throughout | 2.54, 2.15, 2.39 | 13,396 | 2.62, 1.44, 1.42 | 12,624 |
| 1.37 throughout | 1.32, 1.24, 1.32 | 70,103 | 1.42, 1.39, 1.32 | 54,665 |
| 0.69 throughout | 0.67, 0.65, 0.66 | 459,086 | 0.71, 0.71, 0.69 | 372,034 |
| 0.69 on the wall | 1.78, **0.65**, 0.66 | 24,024 | 2.41, **0.74**, 0.72 | 15,093 |
| 0.69 on the rim | 2.16, 0.85, **0.66** | 19,764 | 2.60, 1.13, **0.72** | 13,343 |
| 12 elements a turn | 2.10, 1.36, 1.42 | 21,215 | its Moderate already has it | |
| 24 elements a turn | 1.56, 0.70, 0.72 | 54,908 | (19 a turn) 2.37, 0.95, 0.91 | 19,417 |

- **A size on a named face or edge lands where it should,** so the numbers hold for edges too, not only faces. FreeCAD sets both the same ways.
- **The size asked for is the skin's.** Inside, edges run longer, to 2 times the size in Gmsh and 2.6 in Netgen.
- **Halving the size** made 5 to 7 times the nodes from Gmsh, and 3 to 13 times from Netgen (the bracket, the plate, and a cylinder). Eight would be the volume's share alone.
- **Growth** from fine to coarse is Netgen's `grading`: 0.1, 0.3, and 0.7 gave the bracket 20,535, 12,624, and 11,872 nodes. Gmsh's is by the distance over which a size field fades.

## 5. Failures

### What each did

Each row is one process under a time limit. Linux and macOS agreed on every outcome but one, the needle's.

| Given | Gmsh | Netgen |
|---|---|---|
| Bytes that aren't a B-rep, or half of one | error, from OCCT's reader | error, from OCCT's reader |
| A box with a face missing | **no error, and no volume** | error, naming the four faces round the gap |
| Two boxes overlapping in one shell | error: "A segment and a facet intersect" | error: "Meshing failed!" |
| A prism whose base crosses itself | error from the recipe's build; **conda-forge's ran past 60 s** | error: "OCC-Triangulation could not be built" |
| A box inside out | a sound mesh of the box | error: "Meshing failed!" |
| A step 1 µm high across a 100 mm block | meshed, 10,101 nodes, thinnest angle 0.013° | meshed, 130,353 nodes, 0.46° |
| A wall 1 µm thick beside a bore | meshed, thinnest angle 0.87°, 28 elements inverted | meshed, 0.10°, 85 inverted |
| Two cylinders 1 µm from tangent | meshed, 0.026° | meshed, 0.82° |
| A needle, 0.5 mm across and 500 long, at a quarter of the default size | meshed, 341,972 nodes, 22 s | past 120 s on Linux; meshed on macOS in 117 s, 300,665 nodes |
| 1 GiB of memory, for a mesh that needs far more | error, after 49 s | error, `std::bad_alloc` |
| Killed | gone at once, no file left | the same |

- **No mesh came back partial without a sign of it.** TODO check quality.
- **Netgen's process crashed on macOS after each "Meshing failed!"**, in both builds, as its Python ended. The error had been given by then, so a worker would have answered. It's a reason to end the worker after a failure, not go on with it.
- **Neither has a limit on time.** Netgen can loop, on NIST FTC 07 past 300 s, once it goes on to the volume with faces it couldn't mesh: it prints "NOT ALL FACES HAVE BEEN MESHED" and carries on.
- **Stopping Netgen after the skin fixes that.** `GenerateMesh` takes a first and a last step. Run to the end of the skin, checked, and then run on, it gave the same bytes as in one go. The check is that every face has triangles and every edge of the skin has two. It names the faces at fault in a second or so, before the volume can loop, and tells the core how many nodes to expect.

### As structured errors

| What happened | Code | What it carries |
|---|---|---|
| The skin couldn't be closed | `mesh_failed` | the faces, by name, and the size asked for; "try a smaller size there" |
| The volume couldn't be filled | `mesh_failed` | the mesher's own words as its cause, not its message |
| The mesh came back but fails a check of the core's | `mesh_failed` | which check, and the faces nearest |
| More nodes than the limit | `mesh_too_large`, before the volume starts | the count so far, the faces that hold the most |
| Out of time | `worker_timeout` | the size, and how far it got |
| Killed, or crashed | `worker_crashed` | how it ended |

The last two exist (`crates/silico-core/src/error.rs`), and the names of the first two are the design's to settle. **Memory** needs no code of its own: both meshers say when it's refused, and a process the system kills is `worker_crashed`. What keeps memory in bounds is the limit on nodes: under a gigabyte at 800,000.

**The core checks every mesh,** since neither mesher does, before the solver or a user sees it:

1. There are tetrahedra, every index is in range, and every node is used.
2. Every side of a tetrahedron is another's, or one facet's, with the same middles.
3. Every face has facets, and no facet names a face that isn't there.
4. The Jacobian is positive at all ten nodes of every element, after mending (section 2).
5. The volume is the kernel's, to 1%.

## 6. Speed and memory

One process at a time on the 4-CPU x86 runner, the whole process timed: start, load, mesh, second order, and the arrays read out. Each size was found by trial, so the counts are near the target, not on it.

| Shape | Build and way | About 10,000 nodes | About 100,000 | About 500,000 | Peak at the largest |
|---|---|---|---|---|---|
| Bracket | Gmsh, 1 thread | 0.29 s (10,646) | 1.6 s (99,033) | 11.3 s (482,479) | 372 MB |
| | Gmsh, 1 thread, HXT | 0.24 s | 0.94 s | 4.2 s (444,211) | 324 MB |
| | Gmsh, 1 thread, its high-order optimizer | 0.76 s | 12.3 s | **98 s** | **4,950 MB** |
| | Netgen, 1 thread | 0.91 s (11,177) | 13.8 s (139,672) | 50.8 s (436,695) | 406 MB |
| | Netgen, 4 threads | 0.61 s | 5.9 s | 22.6 s | 421 MB |
| NIST CTC 01 | Gmsh, 1 thread | 0.45 s (13,514) | 1.8 s (98,931) | 11.5 s (470,322) | 322 MB |
| | Gmsh, 1 thread, HXT | 1.3 s | 1.3 s | 5.0 s (456,059) | 340 MB |
| | Netgen, 1 thread | never under 119,092 | 14.3 s (123,756) | 73.8 s (585,480) | 457 MB |
| | Netgen, 4 threads | | 6.9 s | 33.0 s | 481 MB |

- **Gmsh is 5 to 10 times faster**, and its HXT algorithm 2 to 3 times faster again at the top.
- **Threads.** Netgen's four threads halve its time, and give the same bytes (section 3). Gmsh's four change its default algorithm by a twentieth, since only its surfaces run side by side. ARCHITECTURE.md keeps workers to one thread, so the first column of each is the one that counts.
- **Either is small beside the solve.** A static study of 100,000 nodes took CalculiX 30 to 289 s and 1.8 to 4.5 GB (docs/study/simulation-solver.md), and half a million nodes is past what its direct solver suits.
- **The recipe costs nothing:** both builds are within a tenth of conda-forge's.
- Peaks under 260 MB can't be read here: the process that starts each mesh was itself that big when it forked. The bracket at 13,000 nodes peaked at 85 MB, run on its own.

## 7. Several bodies and a bolted joint

Asked for after the rest, for bolted joints. Two plates 60 × 40 × 8 mm, one on the other; a 9 mm clearance hole through both; and an M8 bolt with its nut, one body, 0.5 mm clear of the holes and touching each plate on a ring. Element size 4 mm. Both meshers can do all three things asked, and it doesn't change the recommendation.

**Bodies kept apart.** The three went in as one compound.

| | Nodes shared between bodies | Facets with their own body's face | Nodes in all |
|---|---|---|---|
| Gmsh | 0 | every one, on 22 faces | 8,044 |
| Netgen | 0 | every one, on 22 faces | **54,389** |
| Netgen, a run for each body | none to share | every one | 10,681 |

Netgen refines wherever faces come close, between bodies too, so the bolt's 0.5 mm of clearance filled the holes with small elements. **Mesh each body in a request of its own**: it's five times smaller, a change to one body leaves the others' meshes in the cache, and a body's facets can't be confused with another's.

**One mesh across a shared face.** OCCT's general fuse makes the faces the bodies share one face each (23 faces for the three bodies, where they had 22 apart). Both meshers then mesh it once:

| | Shared faces | Nodes the two plates share | Tetrahedra at fault |
|---|---|---|---|
| Gmsh | 3, every facet between the two right bodies | 842 | 12 |
| Netgen | 3, the same | 943 | 0 |

- The fuse splits a face where another body touches part of it, so faces get new numbers. Fused in the kernel, its history says which face each came from, as for any Silico boolean. That's the way to do it.
- Both can fuse by themselves (`fragment`, `Glue`). Netgen's gave the same numbers as OCCT's own. Gmsh's gave others, with a map.

**A finer ring under the bolt's head.** From radius 4.5 to 6.5 mm, 69.115 mm² by hand, at 0.5 mm in place of 4:

| | Facets under the head | Their mean edge | Area of the facets wholly under it | Nodes |
|---|---|---|---|---|
| Gmsh, nothing asked | 22 | 3.4 mm | 0 | 3,608 |
| Gmsh, imprinted circle | 715 | 0.48 | 69.114 | 29,718 |
| Gmsh, a size field | 550 | 0.54 | 54.4 | 10,268 |
| Netgen, nothing asked | 23 | 2.9 | 2.4 | 3,672 |
| Netgen, imprinted circle | 533 | 0.55 | 69.116 | 12,563 |
| Netgen, a size field | 417 | 0.62 | 56.1 | 10,503 |

- **An imprint gives the head's ring exactly**, as a face of its own that a load can be put on. It's made on a copy of the plate for the mesher alone: the document's solid keeps its faces, and OCCT's splitter says which face each piece came from.
- **A size field changes no face**, and is enough for a finer mesh there, but the ring's edge falls across 110 to 132 facets. A pressure put on the facets whose middles are inside would be off by 0.9% in area at most here.
- Take the imprint where a joint needs the ring, and the field for anything else.

## 8. Licence and process model

### Licence

This is a reading of the sources, not legal advice.

- **Both can be linked into Silico**, which is AGPL-3.0-or-later.
  - Netgen is LGPL-2.1, made for linking into other programs. Its section 3 also lets a copy be taken under the GPL, version 2 or any later one.
  - Gmsh is GPL-2.0-or-later, so it can be taken under version 3, whose section 13 allows combining it with AGPLv3 code.
- **One directory of Gmsh isn't free software here.** `contrib/blossom` (Concorde's Blossom IV matching) is "granted only for use within the Gmsh system" (its README.txt). It serves all-quadrilateral surface meshes, which a tetrahedral mesher doesn't need, and `ENABLE_BLOSSOM=OFF` leaves it out, as the recipe build here does. conda-forge's build has it in, by its own list of build options, so shipping that package would ship it.

### Link it, or start the program

**Recommendation: link the library, in a worker of its own.** `silico-mesh-worker`, a third binary of the `silico-kernel` crate as the STEP worker is, started for each mesh.

- **Why link.**
  - The shape crosses as the binary B-rep the core already holds, and its faces keep their numbers (section 1). The `netgen` program would be driven by files and Tcl; `gmsh` can read only text B-rep or STEP.
  - The worker can stop between the skin and the volume, name the faces that failed, and tell the core how far it is. A program gives a log.
  - The recipe covers one process whole: one OCCT, one math library, the same bytes everywhere (section 3).
  - The mesh comes back over the socket as arrays, with no file to parse.
- **Why its own process.** Netgen crashes and can run without end (section 5), and a mesh takes minutes and up to a gigabyte. The kernel pool's workers serve rebuilds meanwhile, and their code should stay small. ARCHITECTURE.md's rules fit it as they stand: a timeout, a kill, a structured error.
- **Why `silico-kernel`.** ARCHITECTURE.md has it as the only crate that links OCCT, and the STEP worker set the pattern: toolkits linked into that binary alone.
- **What crosses the boundary.** In: the B-rep, sizes as numbers, faces and edges by number. Out: nodes, tetrahedra, facets each with its face's number, and what the worker was told. No name and no text from a user goes in. The core maps names to numbers from its element map, and judges the mesh.
- **What it adds.** 12 MB of library for Netgen, or 21 MB for Gmsh, and 3 to 5 minutes of building on 4 CPUs when its inputs change. Netgen's core and its OCCT layer only: no GUI, no Python. This study drove it through its Python module, which the worker wouldn't have; the same calls are C++ methods (`OCCGeometry(TopoDS_Shape)`, `GenerateMesh`, `SecondOrder`), so the `cxx` bridge would be small.

## 9. Method and runs

| Run | Commit | What it gave |
|---|---|---|
| [51653635016](https://github.com/trevin-lee/silico/actions/runs/51653635016) | `36bd88ba` | The round trips of section 1, and a first look at the rest. Stopped by hand: the largest NIST parts took too long in all eleven ways |
| [51671814253](https://github.com/trevin-lee/silico/actions/runs/51671814253) | `6fbf8857` | Everything else in this note |

The scripts are in this pull request's history, at `6fbf8857`, under `spike/mesher/`: they were deleted before it merged, with their workflow.

- **The shapes.** 327: 298 bodies rebuilt by the kernel worker (every body of the documents in tests/oracle, tests/golden, and the naming proofs, and 23 made for this: a box, M4.9's bracket and its stages, a shelled enclosure, a plate with 15 holes, round primitives, and thin or tiny features) and 29 solids from NIST's 33 STEP files (tests/corpus), 6 to 663 faces each. Of the other four, three repeat a solid and one holds triangles alone.
- **The recipe's builds.** Both meshers' sources, with OCCT's flags, libm shim, and compiler (third_party/occt), linked against the kernel's own OCCT. Netgen without its display code, its Python module kept to drive it. Gmsh without `contrib/blossom`, its windows, or OpenMP, and with libc's `rand` replaced by a fixed generator in each. The import check found only the exact math functions the recipe allows.
- **A run** is one process given a B-rep, a size, and what else the row says. It writes its nodes, tetrahedra, and facets with their face numbers as raw arrays, and two meshes are the same if those bytes are.
- **The check** is a C++ program of its own, linked to the kernel's OCCT, that reads the arrays and the solid and shares no code with either mesher. The Jacobian is worked out at an element's ten nodes and at the four points CalculiX integrates at. Volume and area are integrated on the curved elements.
- **The default size** is SolidWorks Simulation's, max(∛volume / 10, √area / 50) ([GoEngineer](https://www.goengineer.com/blog/what-determines-default-mesh-size-solidworks-simulation)), unless a row says otherwise.

## 10. What wasn't measured

- **Stress.** No mesh here was solved, so nothing says which mesher's gives the better answer for its nodes. Shape and Jacobian are what was measured.
- **The worker itself.** Both meshers were driven from Python, through the same libraries a C++ bridge would call. Its start-up, its socket, and its memory are the build's to measure.
- **Peak memory under 260 MB**, and the memory a mesh needs before it fails, beyond the one case in section 5.
- **Parts past 663 faces**, and assemblies past the one joint.
- **Bodies that overlap, or that touch along a curve or at a point.** The joint's bodies touch on faces.
- **Gmsh's other surface algorithms**, MeshAdapt among them, and sizes given at a vertex.
- **Windows.** Silico doesn't ship there yet.
