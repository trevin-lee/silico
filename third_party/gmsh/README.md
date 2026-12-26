# Gmsh

The mesher of the simulation workspace (docs/design/simulation.md, section 5): the parts of Gmsh 4.15.2 that mesh a solid, built from source with the deterministic recipe (ARCHITECTURE.md, *Deterministic kernel*) against Silico's own OCCT, as a static library. `silico-mesh-worker` alone links it. docs/study/simulation-mesher.md is why it's this mesher and these settings.

```bash
pixi run gmsh                 # builds it: a few minutes when its inputs change, seconds otherwise.
                              # The library is target/gmsh/install, its source target/gmsh/src
pixi run test-gmsh-contents   # proves the check of what's in it rejects what isn't listed
```

- [VERSION](VERSION): where the source comes from, and its hash.
- [series](series), [patches/](patches/): what's changed in it.
- [rand.c](rand.c): the random numbers Gmsh asks the C library for, the same on every platform. libc's own differ, and so would the meshes.
- [contents](contents): what may be in the library, each with its licence.
- [build.sh](build.sh): the build, shared between checkouts as OCCT's is, in `~/.cache/silico/gmsh` (`SILICO_GMSH_CACHE`).

## Patches

| Patch | What it changes |
|---|---|
| [0001](patches/0001-no-step-or-iges.patch) | Gmsh is built without its STEP and IGES readers and writers, which it has no option for. Silico hands it a shape in memory. OCCT's IGES toolkit isn't in Silico's build, and its STEP toolkits belong to `silico-step-worker` alone |
| [0002](patches/0002-obj-reader-optional.patch) | Its option for tinyobjloader, off here, leaves the OBJ reader out. Gmsh drops the header alone, and doesn't compile |
| [0003](patches/0003-inside-out-scores-worst.patch) | Netgen's optimizer, of which Gmsh keeps a copy, scores an element that's inside out worse than any that isn't. It scored one nearly flat worse, and turned others inside out to be rid of it: meshes that overlap themselves, or a crash |

They aren't of the kind OCCT's patch policy allows (third_party/occt/README.md). The first two change no mesh: the files they touch read and write formats. The third changes a mesh that has an element flat enough: of 1,581 asked for of Silico's shapes and NIST's parts it changes seven, none of them for the worse, and mends three (docs/study/simulation-mesher.md, section 2). Drop the first if Gmsh gains such an option, the second once its own works, and the third once its copy of Netgen scores an element inside out as the worst.

## Updating

A new Gmsh changes every mesh, and so every study's results. Besides VERSION, the patches, and `contents`:

- **What Silico reads in its log,** none of it an interface: `Error: ` before an error, `Meshing surface N` as it starts a face, `surface N` and `curve N` in an error, and `remain invalid in surface N`, as it warns of a face it got wrong (crates/silico-kernel/src/gmsh_said.rs), and `Out of memory`, from TetGen's part (cpp/mesh.cpp). A message worded otherwise fails no build: it loses the faces at fault, or takes a want of memory for a fault of the body's.
- **What was read in its source, not in its help:** `Mesh.SmoothRatio` bounds an edge's growth by its square root; `Mesh.MeshSizeFromCurvature` is kept as an `int`; `Mesh.MinimumCircleNodes`, 7, is the fewest pieces it cuts a circle into, whatever the least size; a vertex given no size gets a tenth of the solid's; `Mesh.MaxRetries` lets a face it got wrong be made again one time more than it says, and at 0 refuses any it would; out of tries, it leaves faces with no triangles and reports no error; and a mesh stopped by an exception in the volume leaves Gmsh locked till it's finalized.
- **The tests to look at:** the goldens in crates/silico-kernel/tests/solid_mesh.rs, which are to change; those there of what can't be meshed, for its words; the corner of a real part in the same file, which only the third patch lets it mesh; and `pixi run corpus`, which fails on a part a study can't mesh at its own size.

## Licences

A reading of the sources, not legal advice.

- **Gmsh is under the GPL, version 2 or later,** so it can be taken under version 3, whose section 13 lets it be combined with Silico's AGPL. Its exception for OpenCASCADE and Netgen goes with it.
- **What's in the library is [contents](contents), and nothing else.** Each member is named by its source's path, so the library says so itself: `ar t target/gmsh/install/lib/libgmsh.a`. The build takes those names, and every file of Gmsh's that the compiler read to make them, and fails on one that's neither on the list nor Gmsh's own by its notice.
- **Nothing listed is under the GPL's version 2 alone, or isn't free software.** Netgen's part gives the LGPL's text, 2.1, and names no version; Eigen's files under the LGPL aren't compiled.
- **Two directories of Gmsh's aren't free software,** and are deleted before it's built, as is all of `contrib/` that isn't listed:
  - `contrib/blossom`, "granted only for use within the Gmsh system";
  - `contrib/untangle`, whose HLBFGS is "freely available for non-commercial purposes" and whose ICFS may not be used commercially without its author's word.
- **TetGen's part has two notices.** Its old one, "for non-commercial use", and above it Gmsh's: it's "relicensed under the terms of LICENSE.txt for use in Gmsh thanks to a Software License Agreement" with its owner. The agreement is the owner's and the later, so it's what holds.
- **CI's cache keeps the library** as it keeps OCCT's, with its source and its licences beside it, and never the downloaded archive, which has the two directories above. It keeps no program linked with it.
