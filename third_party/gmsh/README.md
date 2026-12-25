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
| [0003](patches/0003-one-ring-round-an-edge.patch) | Netgen's optimizer, of which Gmsh keeps a copy, leaves an edge alone whose tetrahedra don't make one ring round it. It took them to, and where they didn't it read a point's number it had never set: a crash, or another mesh from run to run |

They aren't of the kind OCCT's patch policy allows (third_party/occt/README.md). The first two change no mesh: the files they touch read and write formats. Nor does the third change one that Gmsh made without reading what it hadn't set. Drop the first if Gmsh gains such an option, the second once its own works, and the third once its copy of Netgen checks.

## Updating

A new Gmsh changes every mesh, and so every study's results. Besides VERSION, the patches, and `contents`:

- **What Silico reads in its log,** none of it an interface: `Error: ` before an error, `Meshing surface N` as it starts a face, `surface N` and `curve N` in an error (crates/silico-kernel/src/gmsh_said.rs), and `Out of memory`, from TetGen's part (cpp/mesh.cpp). A message worded otherwise fails no build: it loses the faces at fault, or takes a want of memory for a fault of the body's.
- **What was read in its source, not in its help:** `Mesh.SmoothRatio` bounds an edge's growth by its square root; `Mesh.MeshSizeFromCurvature` is kept as an `int`; a vertex given no size gets a tenth of the solid's; and a mesh stopped by an exception in the volume leaves Gmsh locked till it's finalized.
- **The tests to look at:** the goldens in crates/silico-kernel/tests/solid_mesh.rs, which are to change; those of what can't be meshed, for its words; and `pixi run corpus`, for the parts a study can't mesh (`UNMESHED`, crates/silico-oracle/src/corpus.rs).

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
