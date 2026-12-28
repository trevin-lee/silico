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

conda-forge's, for its `calculix` package (its feedstock at `1685b023`, 2026-11-22) and its `spooles` (`3377d504`, 2026-09-19), under BSD-3-Clause, © conda-forge contributors ([its text](patches/conda-forge-licence.txt)). Their names are conda-forge's, their paths this archive's. They're not of the kind OCCT's patch policy allows (third_party/occt/README.md): they come with a package its users trust, and most stop malformed input from crashing the reader.

| Patch | What it changes |
|---|---|
| calculix 0001 | A Mohr-Coulomb material whose stress lies on a boundary between two of its rules |
| 0002 | A results file that can't be read stops the three readers of one, in place of a false "out of memory" |
| 0003 | A rotation or moment asked of a plane or axisymmetric node, which has none |
| 0004, 0005, 0007, 0013 | Fluid networks: a table read by the wrong axis at its edges, an argument left out of a call, a neighbour not found, and two loops that tested the wrong element |
| 0006 | Face-to-face contact with a pressure given by a table |
| 0008 to 0012, 0014, 0015 | Malformed input that crashed, hung, or read past an array: each now ends with `*ERROR` and exit 201 |
| 0016, Silico's | The one call of `cubtri.f`, which is never reached, is an error, since that file is left out (*Licences*) |
| 0017, Silico's | Three fluid routines asked OpenMP which thread they're on |
| spooles 0001 | Three pointers given where a number was meant |
| 0002 | An index that overflowed past about 46,000 fronts |

**Left out of conda-forge's:** `avoid-ifport` (Intel's compiler), `mingw_time` (Windows, and a line of timing), `fix-cfd-small-mesh-threads` and SPOOLES's five for its data races (threads, which this build has none of), and changes to makefiles this build doesn't use. **Building with threads would need those five:** without them SPOOLES's threads give wrong answers, and say nothing.

## The platform's math

**`ccx` calls each platform's own math library: Silico's libm shim isn't linked into it** (Fable for the maintainer, 2026-12-24; docs/design/simulation.md, section 15). The shim is Silico's, under the AGPL, and most of CalculiX grants the GPL's version 2 alone. The build fails if `ccx` asks the platform for an inexact function outside the list in [build.sh](build.sh). That list lets `fegetround` through too, which only reads how the processor rounds.

- **A static study's solve calls none of it, and a frequency study's two constants,** π as 4 × atan(1) and ARPACK's 2⁻⁵³ to the double nearest 2/3, each the same double from any library within 0.72 of a unit in the last place. `tests/simulation/math_calls.py` solves the decks on Linux and fails on any other call, naming its routine, and holds both platforms to the two values.
- **So a study of a new kind is tried there first.** If its solve calls more, it isn't offered until the maintainer chooses: the shim linked in (`$SILICO_LIBM_SHIM` in `-lm`'s place, with `cabs csqrt cexp fegetround` the whole allowed list), which needs his grant of the shim's file, or that kind outside invariant 5. `tests/simulation/suite.py` solves CalculiX's own 643 test decks and says which kinds call it.
- **`ccx`'s own error estimate takes the platform's sines** and differs between platforms. Nothing reads it.

gfortran's own `matmul` picks its code by the processor, with fused multiplication on some. Seven files use it: the shells `US3` and `US45`, and one material, `CIARLET_EL`. Silico writes neither.

## Licences

A reading of the sources, not legal advice. The first four rows' texts are in `target/ccx/install/share/licenses`; gfortran's runtime's come with its package, and have to go wherever `ccx` does.

| | Licence |
|---|---|
| CalculiX | The GPL. Its page says version 2 or any later one; most of its files say version 2 and grant no other |
| SPOOLES | Public domain |
| conda-forge's patches to both | BSD-3-Clause |
| ARPACK, LAPACK | BSD-3-Clause |
| gfortran's runtime, linked in | GPL-3.0 with GCC's exception for programs it's linked into; `libquadmath`, LGPL-2.1 or later |
| What's Silico's here: patches 0016 and 0017, and the scripts that build it | The repository's, AGPL-3.0-or-later, unless the maintainer grants another |

- **The linked program isn't given to anyone yet:** it goes in no release, no artifact, and no cache. It can be built and run. No terms satisfy both the GPL's version 2 alone and the AGPL, so what's in it has to be under terms version 2 takes, and so do the scripts that build it, which version 2 counts as its source. The maintainer settles that by granting this directory under GPL-2.0-or-later.
- **Nor does CI keep what's compiled,** which holds patches 0016 and 0017, in a cache that others can read. Each run compiles it again, in about two minutes.
- **Once it can be given, its source goes with it,** or an offer of it: `target/ccx/src`, which is what was compiled, patches and all, and this directory, which compiles it.
- **`cubtri.f` is left out.** It's ACM's Algorithm 584, whose terms are non-commercial. CalculiX has one call of it, for radiation, behind a test that's never true in 2.24 (`factor` is 0, calcview.f), so no result changes. Patch 0016 puts an error in the call's place.
