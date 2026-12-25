# Gmsh or Netgen: the mesher for the simulation workspace

A study for the simulation workspace, ahead of its design. CalculiX needs a mesh of second-order tetrahedra (ten nodes each, its C3D10), and Silico needs every facet of that mesh's skin to say which face of the solid it lies on, so a load on a named face reaches the right nodes after every rebuild. FreeCAD offers two meshers for this, Gmsh and Netgen. This note measures both on Silico's own shapes and recommends one. The design settles.

The solver, FreeCAD's module, and the workspace's UX (docs/study/simulation-ux.md) have notes of their own.

**What was compared.** Gmsh 4.15.2 and Netgen 6.2.2602, each in two builds:

- **stock**: conda-forge's packages;
- **the recipe's**: built from source by Silico's deterministic recipe (ARCHITECTURE.md, "Deterministic kernel"), against the OCCT 7.9.3 that Silico's kernel runs.

Everything ran on GitHub's hosted runners, `ubuntu-24.04` (x86-64, 4 CPUs) and `macos-15` (arm64, 3 CPUs). Section 9 has the runs and the method, section 10 what wasn't measured.

## In brief

**Take Gmsh 4.15.2, linked into a worker of its own by Silico's recipe.**

- **It meshes what people draw.** At the default size it gave a sound mesh of 325 of 327 shapes, all 29 of NIST's files among them. The other two are a sweep that touches its axis and one that overlaps itself. Netgen gave 322. At twice that size, as for a quick first look, Gmsh meshed 28 of NIST's 29, and Netgen 12. At half of it they were alike, 26 and 27 (section 2).
- **Not every mesh it gives is whole.** The 29th, at twice the size, came back torn, with no error. So the core has to check every mesh, and refuse that one (section 5).
- **It gives the same bytes on Linux and macOS:** on all 316 shapes both meshed from the same size, at the default, and run after run with other meshes beside it (section 3). So does Netgen. Neither does as conda-forge builds it.
- **Its elements are nearly as good as Netgen's at the same least size, once its own copy of Netgen's optimizer is on:** a median worst-percentile angle of 24.7° on NIST's parts, against 25.9°. Every folded element of either could be mended (section 2).
- **What it costs:** twice Netgen's nodes, for about the same time in meshing, a minute at most for each of NIST's files, and more in the solve. At the default size 28 of the 29 came to over 100,000 nodes, and six, two parts, to over 500,000, which may be more than the solver can take. At twice the size none passed 250,000 (section 6).
- **How:** 12 elements a turn of a curve, no element under a fifth of the size, one thread, one body a request, and a solid with a whole torus face cut in two first, on a copy. Section 8 has every setting, and what's left for the worker's step to settle.
- **Every facet names its face and every piece of an edge its edge,** by the kernel's own numbers (section 1).
- **Its licence fits** (GPL-2.0-or-later, taken under version 3), with two of its directories left out (section 8).
- **Not known:** which mesher's meshes give the better stress, since none was solved; and how Gmsh would honour the design's fourth number, `growth` (section 10).

**What would change it:** shapes that the two platforms mesh differently from the same size, if Gmsh couldn't be mended. None is known. Netgen, behind the same request, is what to fall back on. It would bring failures of its own on real parts, which no one least size mended (section 2).

**Whether studies are held to the bit** (invariant 5) is the maintainer's to decide (docs/design/simulation.md, section 15). The two answers put to him both hold the mesh to it, and differ on the solve:

- **Yes, mesh and solve:** Gmsh can stand under it. Some of these shapes' meshes go into the stored reference, checked on both platforms, `helices.x0000016` among them (section 3).
- **The mesh alone:** the same, for the mesher. Nothing here changes.
- **If he wanted neither held,** which hasn't been offered, it would open up threads, whose bytes don't always repeat (section 3). It wouldn't change the mesher: the choice rests on what each can mesh.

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

### The edges' pieces, checked

The core will refuse a mesh where two facets that share a side are on different faces and no piece of an edge lies there (docs/design/simulation.md, 4.1). So run 51726020340 took the pieces of every edge (its two ends, its middle, and the edge's number) from all 3,813 meshes it made (each shape twice on Linux and once on macOS, by each mesher, with closed faces cut and not): 1.25 million from Gmsh and 1.88 million from Netgen.

- **Wherever two faces meet, a piece lies there:** 1.15 million such sides in Gmsh's meshes and 1.78 million in Netgen's, and not one without.
- **Every piece is right:** a side of a facet with the same middle, on just the faces its edge joins, given once, and its number the edge's in the kernel's own count. Its ends are within 0.00002 mm of that edge on Silico's shapes, and 0.02 mm on NIST's.
- **Every edge has pieces,** but those with no length, as at a cone's apex: 34 shapes have one, and no piece claims it.
- **Two faces that meet along two edges are among them.** NIST CTC 03's AP242 file has 15 such pairs, by its own text, each the two halves of a round wall, which meet along two lines 4.8 to 51 mm apart; CTC 01's has 12. Every piece's nodes lay within 10⁻¹¹ mm of the edge it named, so one given the pair's other edge would have shown. The core won't have the edges to measure against, and can't find that mistake, so the worker needs a test on such a part.
- **The check can fail:** with edges 1 and 2 swapped, it caught all 20 meshes it was tried on, on each platform.

**Names hold while numbers move.** The bracket is a pad, two pockets, and a fillet. Of the faces two of its stages share by name, 7 of 8 changed number between the pad and the second pocket, 2 of 10 between the pockets, and 10 of 10 between the first pocket and the fillet. Each stage's element map, read with the mesh's numbers, still gave each name its own face: the bracket's one side, for instance, is face 3 and then face 1, with 167 of Gmsh's facets and then 170.

**Take the binary B-rep, in a process that has Silico's OCCT.**

## 2. Mesh quality

327 shapes, each at its default size (section 4), a process and a 300 s limit each: Silico's 298, most of them small and simple, and NIST's 29, which are whole machined parts. Run 51671814253, Linux.

**NIST's 29 files are 11 parts.** Each part comes two or three times, from another CAD system or with its faces cut otherwise: the same box to 0.02 mm and the same volume to 0.2%. Its names make 16 of them, but STC 06 to 10 are FTC 06 to 10 again. So "29 of 29" is 11 independent answers, and the tables count both ways, a part as meshed when every one of its files is.

### What meshed

Each count is of sound meshes: whole, and once mended (below), passing every check section 5 gives the core.

| Way | Silico, of 298 | NIST's files, of 29 | Its parts, of 11 | Median nodes, NIST |
|---|---|---|---|---|
| Gmsh as it comes | 286 | 22 | 7 | 31,000 |
| Gmsh, 12 elements a turn | 281 | **9**: four more came back torn, and four crashed | 3 | 147,000 |
| Gmsh, 12 a turn, nothing under a fifth of the size | 288 | **29** | 11 | 275,000 |
| the same, and its copy of Netgen's optimizer | 288 | **29** | 11 | 267,000 |
| the same, and its own high-order optimizer | 288 | 23 | 8 | 169,000 |
| Netgen as FreeCAD sets it (Moderate, 12 a turn) | 294 | 26 | 10 | 328,000 |
| Netgen, nothing under a fifth | 294 | 28 | 10 | 144,000 |
| Netgen, nothing under a twentieth | 294 | 27 | 9 | 377,000 |

The times NIST's files took, added up, four at once and each on one thread: Gmsh at a fifth 305 s, with Netgen's optimizer 772 s, with its own high-order optimizer 3,003 s (and up to 6 GB); Netgen 2,832 s, at a fifth 723 s, at a twentieth 2,254 s. On the 28 files both meshed at a fifth, Gmsh with Netgen's optimizer took 738 s for 7.93 million nodes, and Netgen 719 s for 4.07 million.

### The elements' shape

The smallest angle between two faces of an element, in degrees: the first percentile of each mesh, then its worst, each the median over the shapes.

| Way | Silico | NIST |
|---|---|---|
| Gmsh, 12 a turn, at a fifth | 18.1, 12.8 | 16.3, 1.5 |
| the same, with HXT | 20, 15.3 | 17.9, 3.6 |
| the same, with Netgen's optimizer | **29.6, 20.4** | **24.7, 5.2** |
| Netgen, at a fifth | 30.4, 20.9 | 25.9, 6.6 |
| Netgen, at a twentieth | 30.4, 21 | 30.5, 10.1 |
| Netgen as FreeCAD sets it | 30.4, 21 | 30.8, 10.9 |

### Folded elements, and mending them

An element is folded where its Jacobian isn't positive at one of its ten nodes or of the four points CalculiX integrates at. Every way but Gmsh's own high-order optimizer leaves some, on curved faces. **Putting a folded element's six middles halfway along its edges, and looking again, mended every mesh** of every way with a least size, in three rounds at most. For Gmsh with Netgen's optimizer that was 31 meshes and 1,208 of 7.8 million elements, and no middle moved more than 0.097 of the size. For Netgen at a twentieth: 32 meshes, 3,771 of 9.5 million, 0.218 (the needle). An element folded with its edges straight can't be mended so. Neither of those ways gave one, but Gmsh with no least size gave five.

### The labels, again

Over 2,869 meshes, 1,262,588 of 1,262,591 facets looked at lay nearest the face they're labelled with. No face was empty, and no number was out of range. The volume was the kernel's to 0.1% in every way with a least size (4% at worst with no sizing by curvature, on a helix).

### Other sizes

Run 51713537487, Linux: NIST's 29 parts, and the 44 of Silico's shapes most likely to fail.

| Size, and the least | Gmsh: NIST's files, parts | Median nodes | Netgen: files, parts | Median nodes | Silico's 44: Gmsh, Netgen |
|---|---|---|---|---|---|
| twice the default, a fifth | **28, 10** | 98,000 | **12, 3** | 34,000 | 39, 40 |
| the default, a fifth | 29, 11 | 267,000 | 28, 10 | 144,000 | |
| the default, a third | **29, 11** | 146,000 | **16, 5** | 59,000 | 38, 40 |
| the default, a tenth | 25, 9 | 394,000 | 27, 9 | 238,000 | 38, 40 |
| half the default, a fifth | 26, 10 | 606,000 | 27, 9 | 254,000 | 37, 40 |

- **Netgen fails on far more real parts once the least size is a third of the default size or more.** Most often its skin comes back open: 14 of the 17 it refused at twice the size. Small features alone don't explain it, since it meshed a step, a wall, and a gap a micrometre across under a least size of 1.7 mm and 0.9 mm. Nor is a smaller least size a cure: it meshed one file of NIST FTC 07 at a fifth, and refused it at a tenth, at a twentieth, and with none; and it refused one of CTC 02 at a fifth, a tenth, and a twentieth, and meshed it with none.
- **Each gave two torn meshes, and no error with them.** Gmsh's are both of CTC 02's AP203 file: at twice the size, two sides that three or more elements share, a facet that isn't the outside of one, and the elements in two pieces; at a tenth, four, three, and three. All its log has is "6 ill-shaped tets are still in the mesh", which sound meshes' logs have too. Netgen's, at a third, hold facets given twice. Why wasn't looked into.
- **Gmsh's three misses with no mesh, at the two finest, are one part,** NIST CTC 04 in three files, past 300 s. FTC 07, in as many files, did mesh: 1.97 to 1.99 million nodes at half the size, in 262 to 268 s and 1.3 GB, and 1.77 to 1.81 million at a tenth, in 198 to 246 s and 1.2 GB.
- **Of Silico's 44, Gmsh misses more.** Four with a whole torus face and the sweep that overlaps itself it refused at every size. It also refused a loft to a point (`naming-scheme-10.k0000006`) at a third, and ran past 300 s on it at half the size, on a cone to its apex at a tenth, and on the sweep that touches its axis at half the size. It meshed the loft and the cone at the default.
- Every folded element could be mended. The farthest a middle moved in Gmsh's was 0.17 of the size, but at half the default size one of CTC 02's moved **twice the size**. The element is sound once mended, but why its middle was so far out wasn't looked into.

### What each refuses, and cutting closed faces

At the default size and a fifth:

- **Gmsh:** eight shapes with a whole torus face ("Impossible to mesh periodic surface"), and two sweeps, one that touches its axis (it runs past 300 s) and one that overlaps itself. Its other surface algorithms don't mend the torus.
- **Netgen:** a cone to its apex, two lofts to a point, the sweep that overlaps itself, and NIST CTC 02.

OCCT can cut a closed face in two (`ShapeUpgrade_ShapeDivideClosed`, one cut), and says which face each piece came from, so labels keep the solid's own numbers: 279,208 of 279,208 facets looked at. Cut always, Gmsh meshes 294 and 24, and Netgen 288 and 27: 13 of the 327 copies aren't valid solids. **Cut only where Gmsh had refused, it meshes 325 of 327,** all but the two sweeps, on both platforms alike (run 51726020340). It gives Netgen nothing.

**Decide the cut from the shape, not from the refusal.** The eight it mends are the ones with a whole torus face, closed both ways round, so cutting those first gives the same 325. Tried uncut, they took 9 to 20 s to be refused, through code that doesn't do the same thing twice (section 3), and 1 s to mesh once cut. The rule itself wasn't tried, nor the cut at any size but the default.

## 3. Determinism

Eight shapes (the study's five, the torus, and two of NIST's), each meshed ten times a way, one process each: five times on one thread, twice on two, three times on four, on both platforms. Two meshes are the same if every byte of their nodes, elements, and facets is.

| Way | Run to run, 1 thread | 1, 2, and 4 threads alike | Linux x86-64 and macOS ARM alike |
|---|---|---|---|
| Netgen, the recipe's | 8 of 8 | 8 of 8 | **8 of 8** |
| Netgen, conda-forge's | 8 of 8 | 8 of 8 | **0 of 8** |
| Gmsh, the recipe's | 7 of 7 it meshed | 7 of 7 | **7 of 7** |
| with Netgen's optimizer | 7 of 7 | 7 of 7 | 7 of 7 |
| with HXT | 7 of 7 | 5 of 7 | 7 of 7, on one thread |
| with its own high-order optimizer | **4 of 6 it meshed** | 4 of 6 | 4 of 6 |
| Gmsh, the recipe's, but libc's `rand` | 7 of 7 | 7 of 7 | **0 of 7** |
| Gmsh, conda-forge's | 7 of 7 | 4 of 7 on Linux, 2 on macOS | **0 of 7** |

- **The recipe makes Netgen the same everywhere,** and Gmsh too but for the cases below. conda-forge's builds never agree between platforms.
- **Gmsh needs `rand` replaced** as well as the recipe: with libc's, no shape agrees between platforms.
- **HXT must have one thread:** with two or four it ran without end on both NIST parts.
- **Gmsh's own high-order optimizer isn't repeatable:** middles moved by up to 6 × 10⁻⁷ mm from run to run.
- **The torus Gmsh refuses isn't refused alike:** what it had made by then differs run to run (5,132 to 5,683 nodes).

**Over all 327 shapes,** Linux against macOS, at the default size, one run each, the recipe's builds, counting the shapes both platforms meshed from the same size:

| Way | The same bytes |
|---|---|
| Gmsh as it comes | 309 of 309 |
| Gmsh, 12 elements a turn | 295 of 295 |
| Gmsh, 12 a turn, nothing under a fifth of the size | 316 of 316 |
| **the same, and its copy of Netgen's optimizer** | **316 of 316** |
| the same again, closed faces cut in two first | 317 of 317 |
| Netgen, nothing under a tenth of the size | 320 of 320 |
| the same, closed faces cut in two first | 315 of 315 |

The first three rows are run 51671814253's, the rest 51726020340's, which compared the edges' pieces too.

**From run to run,** 51726020340 made each of its last four rows' meshes twice on Linux, four at once on four CPUs. Every one came out the same, and every shape refused was refused again. Gmsh's 317 with the optimizer were also the bytes run 51671814253 had made from the same sizes, on another machine.

**At other sizes** the settings recommended ran on Linux alone. 104 more of the recipe's Gmsh meshes can be compared, from sections 1 and 4 to 7, at sizes down to a quarter of the default, with neither a least size nor an optimizer: all 104 are alike.

**One shape was asked for another size on each platform, and its meshes differ,** Gmsh's in every way and Netgen's uncut: `helices.x0000016`, 12,929 nodes on Linux and 12,864 on macOS with the optimizer. That was this study's fault, not Gmsh's. Its script took the size's cube root with each platform's own `pow`, and on this one shape of 327 the two answers were a last bit apart: 1.3887202166693315 mm and 1.3887202166693318. So one last bit in a size can be enough for another mesh. The shape hasn't been meshed from one size on both, so it belongs in the build's own reference. The design is safe from it: it has the core work the automatic size out on `libm` and round it to the nanometre (docs/design/simulation.md, 1.5).

**What could still differ, read in Gmsh's source and never seen to:** `edges_sort` (`src/mesh/meshGFaceBDS.cpp`) treats lengths within 10⁻¹⁰ as equal, which isn't an order, so `std::sort` may answer as each platform's library happens to; and sets and maps are keyed by pointer (`meshGFace.cpp`, `meshGFaceOptimize.cpp`, the high-order optimizer), so their order is the memory's. The second fits the high-order optimizer, which the choice doesn't use, and the torus. The torus has been refused every time, but what's left behind differs from run to run, so nothing should wait on that refusal: cut it first (section 2).

## 4. Sizing

Both take a size for the whole body, for a face, and for an edge, a least size, and a number of elements a turn. **Growth, the fourth number the design sends, is Netgen's, and Gmsh's along edges alone:** see the last point below. The hole wall below is the bracket's 5.5 mm hole, its rim the circle where the wall meets the face; the default size is 2.75 mm. Lengths are of the facets' straight edges, mean, in mm. Gmsh had no optimizer and no least size here, nor in sections 5 to 7 but where they say so.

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
- **The size asked for is the skin's.** Inside, edges run longer, to 2.2 times the size in Gmsh and 2.9 in Netgen.
- **Halving the size** made 5 to 7 times the nodes from Gmsh, and 3 to 13 times from Netgen (the bracket, the plate, and a cylinder). Eight would be the volume's share alone.
- **Growth** from fine to coarse is Netgen's `grading`: 0.1, 0.3, and 0.7 gave the bracket 20,535, 12,624, and 11,872 nodes. **Gmsh limits it along edges alone.** There a size may grow by no more than √`Mesh.SmoothRatio` − 1 for each mm, 0.34 as Gmsh comes, so a ratio of 1.3² would make it 0.3 (`smoothPrimitive`, `src/mesh/meshGEdge.cpp`; read, not measured). Into a face or the volume it spreads the sizes of what bounds them, with no such limit (`Mesh.MeshSizeExtendFromBoundary`), which is how every Gmsh mesh here was made but the size fields'. A field could set one there: its own `Extend`, which fades a boundary's size into `SizeMax` over a distance, or one of ours. Neither was tried.

## 5. Failures

### What each did

Each row is one process under a time limit. Linux and macOS agreed on every outcome but the needle's, and on how Netgen's process ended after some of its errors (below).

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
| 1 GiB of memory, for a mesh that needs far more | error, after 49 s: the one word "Exception" | error, `std::bad_alloc` |
| 2 GiB and 4 GiB, for the same mesh | error: "Out of memory in boundary mesh recovery", after 205 and 217 s | past 240 s, both |
| Killed | gone at once, no file left | the same |

- **Gmsh can give a torn mesh and call it done.** It did so for 4 of the 2,869 meshes of section 2, all with no least size, and for two more in the run at other sizes, which had one, and the optimizer; so did Netgen for two. For an open shell its only sign is that there are no elements. So the core has to look, every time.
- **Gmsh crashes too** (signal 11), on four of NIST's files on each platform, not all the same four, when it's given sizing by curvature and no least size. With a least size it didn't, on any shape at any size tried. Always send one.
- **Cut a whole torus before the first try,** on a copy (section 2). The faces' numbers stay the solid's own. Cutting is no cure for running out of time: the one shape that did at the default size did again once cut.
- **Netgen's process crashed on macOS after each "Meshing failed!"**, in both builds, as its Python ended. The error had been given by then, so a worker would have answered. It's a reason to end the worker after a failure, not go on with it.
- **Neither has a limit on time.** Gmsh ran past 300 s on a sweep that touches its axis, on NIST CTC 04 at the finest sizes, and at one size each on a loft to a point and a cone (section 2). Netgen can loop, on NIST FTC 07 past 300 s, once it goes on to the volume with faces it couldn't mesh: it prints "NOT ALL FACES HAVE BEEN MESHED" and carries on.
- **Stopping after the skin helps with either.** Gmsh makes the edges, the skin, and the volume in three calls, so the nodes can be counted before the volume. In Netgen it ends the loop: `GenerateMesh` takes a first and a last step. Run to the end of the skin, checked, and then run on, it gave the same bytes as in one go. The check is that every face has triangles and every edge of the skin has two. It names the faces at fault in a second or so, before the volume can loop.

### As structured errors

| What happened | Code | What it carries |
|---|---|---|
| The skin couldn't be made | `mesh_failed` | the face, by name, where the mesher gives its number (Gmsh: "Impossible to mesh periodic surface 4"), and the size asked for |
| The volume couldn't be filled | `mesh_failed` | the mesher's own words as its cause, not its message |
| The mesh came back but fails a check of the core's | `mesh_failed` | which check, and the faces nearest |
| More nodes than the limit | `mesh_too_large`, before the volume starts | the count so far, the faces that hold the most |
| Out of time | `worker_timeout` | the size, and how far it got |
| Killed, or crashed | `worker_crashed` | how it ended |

The last two exist (`crates/silico-core/src/error.rs`), and the names of the first two are the design's to settle. **Memory refused has to be told from a shape refused,** or a shape that's sound is remembered as a bad one. Gmsh's word for it was once only "Exception", so the worker should catch the failed allocation itself. A process the system kills is `worker_crashed`.

**What keeps memory in bounds is the limit on nodes.** With the settings recommended, Gmsh took 1.2 to 1.3 GB for 1.8 to 2.0 million nodes on Linux (run 51713537487). macOS holds more for each node: at most 1.1 GB, for 420,000, and 1.6 to 2.6 MB a thousand over its meshes of 250,000 to 565,000 (run 51726020340). So a million may take it 2.6 GB. A mesh that runs without end keeps growing: the sweep had taken 2.2 GB when it was stopped at 300 s.

**The core checks every mesh,** since neither mesher does, before the solver or a user sees it:

1. There are tetrahedra, every index is in range, and every node is used.
2. Every side of a tetrahedron is one other's, or one facet's, with the same middles, and the tetrahedra are all in one piece.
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

- **Without Netgen's optimizer, Gmsh takes a third to a sixth of the time for each node**, and its HXT algorithm is 2 to 3 times faster again at the top.
- **With it, as recommended, Gmsh is about twice as fast for each node, and no faster for a part.** On the 28 NIST files both meshed at a fifth of the size, Gmsh made 10,700 nodes a second and Netgen 5,700, and each took some 12 minutes in all, since Gmsh made twice the nodes (run 51671814253, four at once). The optimizer is most of that: without it Gmsh made 27,900 a second. The slowest NIST part took a minute, for 560,000 nodes, and the slowest shape of all that meshed a minute and a half, a helix of 387,000.
- **Threads.** Netgen's four threads halve its time, and give the same bytes (section 3). Gmsh's four change its default algorithm by a twentieth, since only its surfaces run side by side. ARCHITECTURE.md keeps workers to one thread, so the first column of each is the one that counts.
- **Either is small beside the solve.** A static study of 100,000 nodes took CalculiX 30 to 289 s and 1.8 to 4.5 GB. Half a million took five minutes and 11 GB as a thin wall, and as a solid block isn't expected to fit in 16 GB (docs/study/simulation-solver.md, #807).
- **And the settings recommended get there on real parts.** Of NIST's 29 files at the default size:

  | | Over 100,000 nodes | Over 250,000 | Over 500,000 |
  |---|---|---|---|
  | Gmsh | 28 | 15 | 6: CTC 04 and FTC 07, three files each |
  | Netgen, at a fifth | 21 of the 28 it meshed | 1 | 0 |
  | Gmsh, at twice the size | 15 | 0 | 0 |

  Such a part needs a larger size, and Gmsh can mesh it at one. Whether the automatic size should be larger is the design's to say (W3).
- **The recipe costs nothing:** both builds are within an eighth of conda-forge's.
- Peaks with Netgen's optimizer on are section 5's. Those under 260 MB can't be read here: the process that starts each mesh was itself that big when it forked. The bracket at 13,000 nodes peaked at 85 MB, run on its own.

## 7. Several bodies and a bolted joint

Asked for after the rest, for bolted joints. Two plates 60 × 40 × 8 mm, one on the other; a 9 mm clearance hole through both; and an M8 bolt with its nut, one body, 0.5 mm clear of the holes and touching each plate on a ring. Element size 4 mm. Both meshers can do all three things asked, and it doesn't change the recommendation.

**Bodies kept apart.** The three went in as one compound.

| | Nodes shared between bodies | Facets with their own body's face | Nodes in all |
|---|---|---|---|
| Gmsh | 0 | every one, on 22 faces | 8,044 |
| Netgen | 0 | every one, on 22 faces | **54,389** |
| Netgen, a run for each body | none to share | every one | 10,681 |

Netgen refines wherever faces come close, between bodies too, so the bolt's 0.5 mm of clearance filled the holes with small elements. Gmsh doesn't: 8,326 nodes a body at a time, against 8,044. **Mesh each body in a request of its own** with either: a change to one body leaves the others' meshes in the cache, and a body's facets can't be confused with another's.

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
  - Gmsh is GPL-2.0-or-later, so it can be taken under version 3, whose section 13 allows combining it with AGPLv3 code. The worker's binary is then under both, and Silico offers Gmsh's source and its patches as it does its own.
- **Two directories of Gmsh aren't free software, and must be left out of anything shipped.** conda-forge's build has both in, by its own list of build options, so shipping that package would ship them.
  - `contrib/blossom` (Concorde's Blossom IV matching) is "granted only for use within the Gmsh system" (its README.txt). It serves all-quadrilateral surface meshes. `ENABLE_BLOSSOM=OFF` leaves it out, as the recipe build here did.
  - `contrib/untangle` holds HLBFGS, "freely available for non-commercial purposes", and ICFS, whose "use … for commercial purposes is expressly prohibited" without its author's word. `ENABLE_UNTANGLE=OFF` leaves it out. **This study's build had it in,** found only afterwards. By the source, it runs only when an optimizer is asked for by name ("UntangleTets"), which nothing here did.
- **TetGen's files say two things.** Gmsh recovers a volume's boundary with a part of TetGen, `src/mesh/tetgenBR.h` and `.cxx`, and HXT has a copy of its own, in `contrib/hxt/tetBR/src`. All four files hold TetGen's old notice: "It may be copied, modified, and redistributed for non-commercial use." Gmsh's two say above it that they're "relicensed under the terms of LICENSE.txt for use in Gmsh thanks to a Software License Agreement" with TetGen's owner. HXT's two don't; `contrib/hxt/CREDITS.txt` says it for them. We read the agreement as what holds: it's the owner's, and later. `ENABLE_HXT=OFF` would leave out the copy that doesn't say so, and nothing recommended here uses HXT.
- **The rest of `contrib/` that the build has in** gives the GPL 2 or later, the LGPL, MPL 2.0, Apache 2.0, BSD, MIT, or zlib licences, by each directory's own notice; not every file was read. Metis is Apache 2.0, which goes with the GPL's version 3 and not its version 2: another reason to take Gmsh under version 3. Much of it is for other work, by its own options' descriptions (Metis splits a mesh for parallel solvers, voro++ makes hexahedra, Nii2mesh reads voxel images), so the build should turn off what it can, and check that the bytes don't move.

### Link it, or start the program

**Recommendation: link the library, in a worker of its own.** `silico-mesh-worker`, a third binary of the `silico-kernel` crate as the STEP worker is, started for each mesh.

- **Why link.**
  - The shape crosses as the binary B-rep the core already holds, and its faces keep their numbers (section 1). The `netgen` program would be driven by files and Tcl; `gmsh` can read only text B-rep or STEP.
  - The worker can stop between the skin and the volume, name the faces that failed, and tell the core how far it is. A program gives a log.
  - The recipe covers one process whole: one OCCT, one math library, the same bytes everywhere (section 3).
  - The mesh comes back over the socket as arrays, with no file to parse.
- **Why its own process.** Gmsh has crashed and has run without end (section 5), and a mesh can take a minute or more and hundreds of megabytes. The kernel pool's workers serve rebuilds meanwhile, and their code should stay small. ARCHITECTURE.md's rules fit it as they stand: a timeout, a kill, a structured error.
- **The settings, as measured.** `General.NumThreads` 1; `Mesh.MeshSizeMax` the size; `Mesh.MeshSizeMin` a fifth of it; `Mesh.MeshSizeFromCurvature` 12; `Mesh.Algorithm3D` 1, not HXT; `Mesh.Optimize` 1 and `Mesh.OptimizeNetgen` 1; `Mesh.HighOrderOptimize` 0. The edges and the skin are made with `Mesh.ElementOrder` 1, and it's set to 2 before the volume: set earlier, it gives another mesh. The core mends folded elements after.
- **Node order.** CalculiX's ten-node element is Gmsh's with the last two nodes exchanged.
- **Why `silico-kernel`.** ARCHITECTURE.md has it as the only crate that links OCCT, and the STEP worker set the pattern: toolkits linked into that binary alone.
- **What crosses the boundary** (docs/design/simulation.md, 4.1). In: each body's B-rep, and four numbers, `size`, `least`, `per_turn`, and `growth`. Out: nodes, tetrahedra, facets each with its face's number, **each three-node piece of an edge with the edge's number**, and what the worker was told. No name and no text from a user goes in. The core maps names to numbers from its element map, and judges the mesh.
- **What it adds.** 21 MB of library for Gmsh, or 12 MB for Netgen, and 3 to 5 minutes of building on 4 CPUs when its inputs change. No GUI, no Python: this study drove Gmsh through its Python module, which has the same calls as its C++ API, the one the `cxx` bridge would use (`importShapesNativePointer`, `generate`, `getNodes`, `getElements`). Gmsh links OCCT's STEP toolkits, which only `silico-step-worker` links today; its STEP reader and writer could be patched out as its IGES ones were here.

### What the worker's step has to settle

SIM.4 of docs/roadmap/simulation.md builds this. The study leaves it these:

1. **The build, and the bytes checked again after it.** `ENABLE_BLOSSOM=OFF`, `ENABLE_UNTANGLE=OFF`, and `ENABLE_HXT=OFF`, for the terms above; whatever else of `contrib/` it can do without; and Gmsh's STEP reader and writer patched out.
2. **`growth`** (section 4): `Mesh.SmoothRatio` along edges, and whether a size field can keep to it in faces and the volume. If none can, the request loses it.
3. **The cut as a rule read from the shape:** which faces it takes, at more sizes than the default.
4. **`helices.x0000016`**, meshed from one size on both platforms, in the determinism reference, with sizes worked on `libm` and rounded.
5. **Torn meshes.** NIST CTC 02's AP203 file at twice the default size is one, for a test that the core refuses it.
6. **An edge's number where two edges join the same two faces** (section 1), on the worker itself: CTC 03's AP242 file, or a half-round pad.
7. **Memory refused, told apart** from a shape refused (section 5), and what macOS holds near the limit on nodes.
8. **The middle that moved twice the size** (section 2).

## 9. Method and runs

| Run | Commit | What it gave |
|---|---|---|
| [51653635016](https://github.com/trevin-lee/silico/actions/runs/51653635016) | `36bd88ba` | The round trips of section 1, and a first look at the rest. Stopped by hand: the largest NIST parts took too long in all eleven ways |
| [51671814253](https://github.com/trevin-lee/silico/actions/runs/51671814253) | `6fbf8857` | Sections 4 to 7, and 2 and 3 but for the rows below. Its last step ran out of its time on both platforms, with every deciding way done on Linux and Gmsh's first three on macOS |
| [51713537487](https://github.com/trevin-lee/silico/actions/runs/51713537487) | `fbbf46e3` | Other sizes, Gmsh's other surface algorithms, and closed faces cut in two (section 2). Linux only |
| [51726020340](https://github.com/trevin-lee/silico/actions/runs/51726020340) | `a324b3b7` | The pieces of every edge (section 1); all 327 shapes on both platforms, twice on Linux, for the two ways left standing, with closed faces cut and not (section 3); and memory (section 5) |

The scripts are in this pull request's history, at `a324b3b7`, under `spike/mesher/`, and what reads their results at `04ca511c`, under `docs/study/mesher-scratch/`. They were deleted before it merged, with their workflow. **The meshers as built weren't kept,** and mustn't be: they hold Silico's `libm` shim, and Gmsh's hold `contrib/untangle` (section 8).

- **The shapes.** 327: 298 bodies rebuilt by the kernel worker (every body of the documents in tests/oracle, tests/golden, and the naming proofs, and 23 made for this: a box, M4.9's bracket and its stages, a shelled enclosure, a plate with 15 holes, round primitives, and thin or tiny features) and 29 solids from NIST's 33 STEP files (tests/corpus), 6 to 663 faces each. Of the other four, three repeat a solid and one holds triangles alone.
- **The recipe's builds.** Both meshers' sources, with OCCT's flags, libm shim, and compiler (third_party/occt), linked against the kernel's own OCCT. Netgen without its display code, its Python module kept to drive it. Gmsh without `contrib/blossom`, its windows, or OpenMP, and with libc's `rand` replaced by a fixed generator in each. The import check found only the exact math functions the recipe allows.
- **A run** is one process given a B-rep, a size, and what else the row says. It writes its nodes, tetrahedra, and facets with their face numbers as raw arrays, and two meshes are the same if those bytes are.
- **The check** is a C++ program of its own, linked to the kernel's OCCT, that reads the arrays and the solid and shares no code with either mesher. The Jacobian is worked out at an element's ten nodes and at the four points CalculiX integrates at. Volume and area are integrated on the curved elements.
- **The default size** is max(∛volume / 10, √area / 50), unless a row says otherwise. A reseller's page says it's SolidWorks Simulation's, and gives the constants in an image ([GoEngineer](https://www.goengineer.com/blog/what-determines-default-mesh-size-solidworks-simulation)). SolidWorks' own help doesn't give them.

## 10. What wasn't measured

- **Stress.** CalculiX was never run on any of these meshes, so nothing says which mesher's gives the better answer for its nodes. "Quality" here is angles and Jacobians.
- **More real parts.** NIST's 29 files are 11 parts (section 2), and the other 298 shapes are Silico's own, small and kind to both.
- **How Gmsh would honour the design's `growth`** (section 4).
- **What a load loses to straightening.** A straightened middle lies off the surface, by up to a tenth of the size at the default sizes, and the load's area is worked out on the mesh.
- **Why Gmsh tore two meshes of NIST CTC 02** (section 2), and whether a cut or another size mends it.
- **The settings recommended on macOS at any size but the default,** its bytes there among it.
- **Closed faces cut at any size but the default.**
- **The worker itself.** Both meshers were driven from Python, through the same libraries a C++ bridge would call. Its start-up, its socket, and its memory are the build's to measure.
- **The memory a mesh needs before it fails,** beyond the one mesh in section 5, and any mesh on macOS past 565,000 nodes. The design's cap is 1,000,000.
- **Parts past 663 faces**, and assemblies past the one joint.
- **Bodies that overlap, or that touch along a curve or at a point.** The joint's bodies touch on faces.
- **Sizes given at a vertex.**
- **Windows.** Silico doesn't ship there yet.
