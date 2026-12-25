# CalculiX

The solver of the simulation workspace (docs/design/simulation.md), built from source: `ccx` of CalculiX 2.24, with its own direct solver, SPOOLES 2.2; ARPACK for frequencies; and the reference BLAS and LAPACK. It's a program of its own that Silico will start and speak to through files, never linked into anything of Silico's. docs/study/simulation-solver.md is why it's this version, these parts, and one thread.

```bash
pixi run ccx        # builds it: a minute or two when its inputs change, seconds otherwise.
                    # The program is target/ccx/ccx, its sources and licences beside it
pixi run test-ccx   # its answers against those by hand, and against every digit and bit it's
                    # been found to give (tests/simulation/run.sh)
```

The .github/workflows/calculix.yml lane runs both on Linux x86-64 and macOS ARM, for changes to what's here.

- [VERSION](VERSION): where each source comes from, and its hash.
- [series](series), [patches/](patches/): what's changed in them.
- [build.sh](build.sh): the build. The C is compiled with the recipe's clang and flags (`target/occt/recipe.env`), the Fortran with gfortran 15.3.0, pinned in an environment of its own in pixi.toml, without fused multiply-add or its vectorizer. No OpenMP: one thread.
- **Shared between checkouts** are the sources and everything compiled from them, as OCCT's builds are, in `~/.cache/silico/ccx` (`SILICO_CCX_CACHE`). Each checkout links its own program (*Licences*).

## Patches

conda-forge's, for its `calculix` package (its feedstock at `1685b023`, 2026-11-22) and its `spooles` (`3377d504`, 2026-09-19), under BSD-3-Clause, © conda-forge contributors. Their names are conda-forge's, their paths this archive's. They're not of the kind OCCT's patch policy allows (third_party/occt/README.md): they come with a package its users trust, and most stop malformed input from crashing the reader.

| Patch | What it changes |
|---|---|
| calculix 0001 | A Mohr-Coulomb material whose stress lies on a boundary between two of its rules |
| 0002 | A results file that can't be read stops the three readers of one, in place of a false "out of memory" |
| 0003 | A rotation or moment asked of a plane or axisymmetric node, which has none |
| 0004, 0005, 0007, 0013 | Fluid networks: a table read by the wrong axis at its edges, an argument left out of a call, a neighbour not found, and two loops that tested the wrong element |
| 0006 | Face-to-face contact with a pressure given by a table |
| 0008 to 0012, 0014, 0015 | Malformed input that crashed, hung, or read past an array: each now ends with `*ERROR` and exit 201 |
| 0016, Silico's | `cubtri.f` isn't called, since it's left out (*Licences*) |
| 0017, Silico's | Three fluid routines asked OpenMP which thread they're on |
| spooles 0001 | Three pointers given where a number was meant |
| 0002 | An index that overflowed past about 46,000 fronts |

**Left out of conda-forge's:** `avoid-ifport` (Intel's compiler), `mingw_time` (Windows, and a line of timing), `fix-cfd-small-mesh-threads` and SPOOLES's five for its data races (threads, which this build has none of), and changes to makefiles this build doesn't use. **Building with threads would need those five:** without them SPOOLES's threads give wrong answers, and say nothing.

## What it calls

The platform's math it calls is `cabs`, `csqrt`, and on macOS `cexp`, for Fortran's complex numbers: `third_party/occt/scripts/check-math-imports.sh` fails the build on any other. CalculiX comes to those three for rotating parts and cyclic ones, which Silico doesn't solve. Before it does, the shim has to give them.

gfortran's own `matmul` picks its code by the processor, with fused multiplication on some. Seven files use it: the shells `US3` and `US45`, and one material, `CIARLET_EL`. Silico writes neither.

## Licences

A reading of the sources, not legal advice. Each text is in `target/ccx/install/share/licenses`.

| | Licence |
|---|---|
| CalculiX | The GPL. Its page says version 2 or any later one; most of its files say version 2 and grant no other |
| SPOOLES | Public domain |
| ARPACK, LAPACK | BSD-3-Clause |
| gfortran's runtime, linked in | GPL-3.0 with GCC's exception for programs it's linked into; `libquadmath`, LGPL-2.1 or later |
| **The libm shim, linked in** | **AGPL-3.0-or-later: Silico's own** |

- **So the linked program can't be given to anyone yet.** No terms satisfy both the GPL's version 2 alone and the AGPL. It can be built and run. It's settled once the shim's owner, the maintainer, also licenses it under terms version 2 takes, or CalculiX's author says "or any later version". **Until then it goes in no release, no artifact, and no cache.** The build caches everything short of the link, and check-shim-absent.sh fails it if the shim is in any of that.
- **Once it can be given, its source goes with it,** or an offer of it: `target/ccx/src`, which is what was compiled, patches and all, and this directory, which compiles it.
- **`cubtri.f` is left out.** It's ACM's Algorithm 584, whose terms are non-commercial. CalculiX calls it for the radiation between two faces that touch; such a study now ends with an error.
