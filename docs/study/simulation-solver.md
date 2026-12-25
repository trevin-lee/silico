# CalculiX as the simulation workspace's solver

A study for the simulation workspace, begun ahead of its design (docs/design/simulation.md), which has since merged. It answers six questions about CalculiX's solver, `ccx`, by measurement: where to get it, whether its results repeat, whether they're right, how it fails, what it costs, and how it should run under Silico's worker rules. It recommends; the design settles. The mesher, FreeCAD's module (docs/ports/fem.md), and the workspace's UX each have a study of their own.

**What was measured.** CalculiX 2.24, on GitHub's hosted runners: `ubuntu-24.04` (x86-64, 4 CPUs, 16 GB) and `macos-15` (ARM, an Apple M1's 3 CPUs, 7 GB). Nothing was run on a developer's machine. Two builds: conda-forge's package, and one from source by the deterministic recipe's compilers and flags, linked with Silico's `libm` shim and without it. Each run is cited by its ID, and section 8 lists them with the commits that held the temporary workflows, which are gone from this branch.

**The decks and the scripts are kept**, in `tests/simulation/`: `check.py` compares ccx with the answers by hand, each mesh allowed the error it was measured to have, a tenth more, and 0.02%; `edges.py` gives it 49 bad decks and then bad circumstances, and tells what came of each; `measure.py` measures repeatability, speed, and memory, and hashes the results of 54 generated studies; `modes.py` finds the frequencies of parts nothing holds; and `thin.py` judges a balance's limits on thin parts. Each takes the path of a `ccx` and needs only Python. `build-ccx.sh` is the build from source, with the shim; the program without it was linked from the same objects, by the runs' workflow. They're evidence for this note and a start on the real tests; no gate runs them. SIM.1 of docs/roadmap/simulation.md brings the build to keep, and with it what counted ccx's calls and solved CalculiX's own decks. The deck of the joint in contact comes with that joint's study.

## In brief

- **Use it.** CalculiX gives the right answers for the workspace's first studies. Every answer by hand is met, or missed by an amount that shrinks as the mesh is refined, but for the stress where a support ends, which theory leaves without a limit. Of two published benchmarks, one is met to within 1%; in the other the modes its line supports carry drift away from the reference, by 7% at most, and the one they don't carry is met (section 3).
- **Build it from source.** By the deterministic recipe's compilers and flags it's one 7.5 MB program, built in one to two minutes with gfortran added to the toolchain, and gives the conda-forge package's answers to every printed digit (section 1).
- **Run it on one thread, with its own direct solver, SPOOLES.** Built from source, that gives the same bytes on Linux x86-64 and macOS ARM: every movement, stress, and force of 42 static studies, and every eigenvalue and shape of 12 frequency ones. So a study's solve can keep invariant 5, given the same mesh (section 2). On four threads the package doesn't agree even with itself.
- **Run it as a program of its own,** started for each solve by a worker of Silico's, in a private directory (section 6).
- **It's built without Silico's `libm` shim,** on each platform's own math library (ruled for the maintainer on 24 December 2026, his veto open). A static study's solve calls none of that library's inexact functions, and a frequency study's takes two constants from it, which any sound library gives as the same doubles, so there's nothing for the shim to make alike (section 2). With it and without, all 54 of those studies gave the same bytes, on both platforms. And it had a cost: it's AGPL, and if ccx is under the GPL's version 2 alone, as most of its files say, a program with both in it can't be given to anyone (section 1).
- **One licence question has to be settled before the build from source ships.** The GPL's version 2 counts the scripts that build a program as part of its source, so Silico's own, and its patches to ccx, have to be under terms version 2 takes. The maintainer can grant them (section 1).
- **Never take its word that it succeeded.** It exits 0 for a body flying off, for stresses that aren't numbers, and for a results file cut short by a full disk. Seven checks catch what can be caught, and in a static study a balance of the forces is the best of them (section 4).
- **It's quick enough for a bracket and not for an engine block.** 10,000 nodes take a second or two, 100,000 take half a minute as a thin wall and five minutes as a solid block, and we don't expect 500,000 nodes of solid to fit in 16 GB (section 5).

## 1. Getting ccx

### conda-forge's package

`calculix` 2.24 is on conda-forge for Linux x86-64 (build `pl5321h92dc11e_0`) and macOS ARM (`pl5321h2d49dd8_0`), as well as Windows. Adding it with pixi took under a second.

| | Linux x86-64 | macOS ARM |
|---|---|---|
| The package | 2.6 MiB | 2.5 MiB |
| With all it needs, on disk | 86 MB, 11 packages | 26 MB |
| Direct solver | SPOOLES 2.2, linked in, multithreaded | the same |
| Iterative solvers | ccx's own: conjugate gradients, with scaling or incomplete Cholesky | the same |
| PaStiX, PARDISO, TAUCS | none: `SOLVER=PASTIX` ends with `*ERROR in linstatic: the PASTIX library is not linked` and exit 201 | the same |
| Eigenvalues | ARPACK 3.9.1, a shared library | the same |
| BLAS and LAPACK | OpenBLAS 0.3.34, a shared library | the same |
| Threads | OpenMP and POSIX threads (`OMP_NUM_THREADS`, `CCX_NPROC_EQUATION_SOLVER`) | the same |

- **It's patched, and the patches matter.** The recipe applies 17 (18 on macOS). Most make malformed input stop with a message where ccx would crash; they come from fuzzing its reader. SPOOLES carries its own, for data races in its threaded factorization that gave results wrong by as much as the results themselves, worst on ARM. A build of our own would have to carry both sets.
- **The source moved under it.** `ccx_2.24.src.tar.bz2` was replaced in place on 18 December 2026, so its hash is no longer the recipe's, and the recipe can't rebuild from that address. The package is unaffected. A source build should pin the Git tag, `v2.24` of `Dhondtguido/CalculiX` (`57a4e718102da4af484911f9c3cd753849d454ab`), or keep the archive.
- **OpenBLAS picks its code by the CPU it finds.** So the package's results may depend on the processor, not only on the platform. We didn't try two processors of one platform on purpose (section 8).

### From source, by the recipe

The recipe (ARCHITECTURE.md, Determinism) is a pinned clang, `-O2 -ffp-contract=off`, no platform math library, and one thread. The build keeps all but the third (section 2). CalculiX is 190 C files and 987 Fortran ones, about 339,000 lines, and the recipe has no Fortran compiler.

- **gfortran 15.3.0 is on conda-forge for both platforms.** LLVM's flang isn't: 21.1.8, the recipe's clang's own version, is there for Linux x86-64 and not for macOS ARM. So the Fortran would be GCC's and the C clang's, with `-ffp-contract=off` for both, and gfortran's runtime linked in statically.
- **The cost of the toolchain** is 1.7 GB on disk on Linux for clang and gfortran together, and 0.9 GB on macOS.
- **The build** needs no configure step: SPOOLES (317 files), the reference BLAS and LAPACK in place of OpenBLAS (685), ARPACK (32), and CalculiX (1,174), compiled side by side and linked into one binary, with the recipe's `libm` shim or without. That was 73 to 119 seconds on Linux's 4 CPUs and 123 to 158 on macOS's 3, against OCCT's three minutes.
- **It carried none of conda-forge's patches.** The ones to SPOOLES are for threads it was built without. Without the ones to ccx's reader it ends as the package does on every one of section 4's decks but two that aren't decks at all: given an empty file or one of noise, which the package refuses, it crashed on Linux, and on macOS said it had finished and left no results (run 51704458497). Silico would write neither, but a build to ship should have the patches.
- **What it needed.** SPOOLES's 1999 C has pointer conversions clang 21 refuses unless told not to, and without OpenMP one function ccx's Fortran calls (`omp_get_thread_num`) has to be supplied.
- **What came out** is one binary, 7.5 MB on Linux and 6.2 on macOS, which needs the platform's C library and gfortran's quad-precision runtime (`libquadmath`), and nothing else. Its values for section 3's cases are the package's to the last digit printed, on both platforms. It's no slower on one thread: LE10's 54,145 nodes take 40.5 seconds, where the package took 45 on another runner.
- **The import check finds calls it doesn't allow.** With the shim it's `cabs` and `csqrt`, and `cexp` on macOS, which Fortran's complex arithmetic makes, for rotating and cyclic models. Without it it's sixteen functions on macOS and as many on Linux, `sin`, `pow`, and `log` among them. Section 2 says which of them a study's solve comes to: none whose argument depends on the study. So the check would hold ccx to a list of its own, and a new kind of study to that section's.
- **gfortran also called glibc's vector math, and that check can't see it.** The first Linux build took sines, cosines, exponentials, logarithms, and powers, at 17 places, from `libmvec`, a library beside `libm` whose functions are rounded otherwise, whose code is picked by the processor, and which macOS doesn't have. None of the places is on a linear static or plain modal study's path (a trace of the binary puts them in cyclic symmetry, crystal and Mohr-Coulomb materials, sensitivity, and shells). `-fno-tree-vectorize` stops it, and `build-ccx.sh` now fails if it comes back. Built so, Linux still gives section 2's four models the bytes macOS does (run 51693025771).
- **And gfortran's own `matmul` picks its code by the processor** (AVX, AVX2 with fused multiplication, AVX-512). Seven of CalculiX's files use it, its own shells and one material law. No study in the first version's scope does, but one of shells would.

### PaStiX

ccx can use PaStiX 6 in place of SPOOLES, and it's several times faster (section 5). conda-forge has the library, for Linux alone, and not a ccx built with it. We built one, with GCC (run 51655794070):

- **Only conda-forge's newest build of PaStiX works.** The older ones were built with no way to order a matrix, so ccx linked with them stops with exit 1 at the first solve. Build 9 has Scotch's.
- **Its answers are right:** all of section 3's static values, to the last digit printed.
- **Its modal answers were not: every frequency came back as 0,** with exit 0 and "Job finished". ccx's own build file wants 64-bit integers with PaStiX, and conda-forge's ARPACK takes 32-bit ones, which we think is why. A build of ccx has to be checked with every kind of study it will run, not one.
- **Out of memory is a crash,** a `SIGSEGV` with nothing said (500,000 nodes, a 14 GB limit).
- **On macOS, and under the recipe, nobody has built it for us:** PaStiX, its sparse-matrix library, Scotch, hwloc, and a real BLAS, all from source.

### Which licence

This is a reading of the sources, not legal advice.

- **The authors say two things.** The project's page (`http://www.calculix.de/`) gives the program under the GPL, "either version 2 of the License, or (at your option) any later version", and conda-forge labels it so. In the source, 1,142 files say "published by the Free Software Foundation(version 2)" and grant no later one; 13 mention a later version.
- **Why it matters.** Silico is AGPL-3.0-or-later. Code under the GPL's version 2 alone can't be linked into it; code under version 2 or later can.
- **A program of its own keeps Silico clear of it.** Started as a separate program and spoken to through files, ccx is distributed beside Silico, not combined with it, and either reading allows that. Silico would ship ccx's source, or an offer of it, with the binary, and its licence's text.
- **The shim would put Silico's own code into ccx.** `third_party/occt/libm-shim` is AGPL-3.0-or-later, as the rest of Silico is. If ccx is under version 2 alone, a program with both in it can be built and run, and not given to anyone, since no terms satisfy both. So it's left out, since no study in scope needs it (section 2). Should a later kind need it, the maintainer, whose code it is, would first have to offer that file under terms version 2 accepts too, MIT say.
- **So would the scripts that build it, in their way.** Version 2 counts as a program's source "the scripts used to control compilation and installation of the executable" (its section 3). Silico's build of ccx and its patches to it are Silico's, and AGPL until he grants them. Under GPL-2.0-or-later they'd satisfy ccx either way. **This is the maintainer's to decide,** and until he has, no linked ccx goes into a release, an artifact, or a cache that others can read.
- **What else it links.** SPOOLES is in the public domain, and ARPACK and LAPACK are BSD, so conda-forge's build raises nothing more. The build from source adds gfortran's runtime, GPL-3.0 with an exception for programs it's linked into, and `libquadmath`, LGPL-2.1 or later, shipped beside it as a library of its own. PaStiX is LGPL-3.0, which can't be combined with version 2 alone, so shipping ccx with PaStiX does depend on the authors' "any later version". PARDISO is Intel's, and not free software.
- **One file to leave out:** `cubtri.f`, which works out radiation view factors, is ACM's Algorithm 584, under ACM's non-commercial terms. A build of our own could drop it with the radiation routines that call it.
- **Worth asking.** One line from the author saying "version 2 or later" would settle all of this, the scripts, the shim, and PaStiX with it. A draft is for the maintainer to send, if he wants it.

## 2. Do the results repeat?

Three static models and one modal, solved again and again. ccx's restart file holds its displacements and stresses as doubles, so these are compared in full, not as the six digits of its text results. "Different" counts distinct results over all the runs; the differences are the largest of any value, over the largest value in the model.

Models: a cantilever (6,561 nodes), NAFEMS LE10 (54,145), and a thick cylinder (6,021 nodes, C3D20R).

| conda-forge's build | Runs | Different results | Stress, run to run | Stress, from one thread's |
|---|---|---|---|---|
| **1 thread** | 5 each | **1**, on both platforms | identical | |
| All threads (4 and 3) | 15 each | **15**: no two runs agree | up to 3 × 10⁻¹² | up to 1.3 × 10⁻¹¹ |
| All threads, SPOOLES on 1 | 5 each | 1 | identical | up to 1.3 × 10⁻¹² |
| 1 thread, SPOOLES on all | 10 each | 10 | up to 4 × 10⁻¹² | up to 1.1 × 10⁻¹¹ |
| Iterative, scaling, 1 thread | 3 each | 1 | identical | up to 7 × 10⁻⁵ |
| Iterative, Cholesky, 1 thread | 3 each | 1 | identical | up to 1.7 × 10⁻³ |
| Modal (ARPACK), 1 thread | 5 | 1 | identical | |
| Modal (ARPACK), all threads | 10 | 10 | | |

- **One thread is repeatable to the bit; SPOOLES on more than one never is.** Its threads add into the same fronts in whatever order they finish. Threads in the rest of ccx repeat, but give another answer for each count.
- **Linux x86-64 and macOS ARM don't agree to the bit in conda-forge's build**, even at one thread: 6 × 10⁻¹² of the greatest displacement and 1.3 × 10⁻¹¹ of the greatest stress in the cantilever, and 1.6 × 10⁻¹³ or less in the other two. ARM's compiler fuses multiplications and additions, and OpenBLAS has different code for each.
- **Text hides most of it, and not all.** The results file rounds to six digits, and between platforms 239 of the cantilever's 33,953 lines still differ, and 8,776 of the cylinder's 27,185, whose stresses that ought to be 0 are printed as noise.
- **The iterative solvers are repeatable and wrong in the fifth digit, or the third.** They stop at a tolerance fixed in the source (10⁻⁴). They aren't a substitute for the direct solver's answer.

**The build from source,** with the shim, the same models (runs 51648042036 on Linux and 51666150753 on macOS):

| Our build | Runs, on each platform | Different results | From one thread's | Linux against macOS |
|---|---|---|---|---|
| **1 thread** | 5 each | **1** | | **identical, every byte** |
| Every thread (4 on Linux, 3 on macOS) | 15 each | 1 | up to 1.4 × 10⁻¹² | not the same count |
| Iterative, both kinds, 1 thread | 3 each | 1 | | **identical, every byte** |
| Modal, 1 thread | 5 | 1 | | **identical, every byte** |

- **On one thread, Linux x86-64 and macOS ARM give the same bytes.** That's every displacement and stress of the three static models as doubles (up to 54,145 nodes, 8.8 MB of them), by the direct solver and by both iterative ones; the modal model's eigenvalues, shapes, and matrices (12.5 MB); and every line of text the two runs both wrote.
- **It repeats at any thread count,** because its SPOOLES has no threads of its own, which is where the package's differences came from. Each count still has its own answer, so the count has to be fixed: one.
- **It isn't the package's to the bit:** up to 1.7 × 10⁻¹¹ of the greatest stress away (LE10), from another BLAS and another compiler. The direct solver's differences in this section are all of that size, and nothing an engineer would see.

**Fifty-four generated studies, on both platforms, with the shim and without** (run 51704458497, each platform's two programs linked from the same objects). 36 blocks pushed out of shape and pulled, a third of them under a pressure too and a third under their own weight; 6 thick cylinders; and the 12 lowest frequencies of 12 blocks, half of them held. They have 125 to 2,535 nodes, and `measure.py studies` makes them again. How many gave the same bytes, every double compared:

| | Movements | Nodal stresses | Forces | Frequencies: eigenvalues, shapes, and both matrices |
|---|---|---|---|---|
| **Without the shim, Linux against macOS** | **42 of 42** | **42 of 42** | **42 of 42** | **12 of 12** |
| With it, Linux against macOS | 42 of 42 | 42 of 42 | 42 of 42 | 12 of 12 |
| Linux, without against with | 42 of 42 | 42 of 42 | 42 of 42 | 12 of 12 |
| macOS, without against with | 42 of 42 | 42 of 42 | 42 of 42 | 12 of 12 |

- **`ERROR` is each platform's own without the shim:** ccx's estimate of its stresses' error, which a deck that asks for stresses gets unasked (section 6), is alike in 10 of 42. It's worked out after the solve, with a cosine and an arctangent. Nothing should read it.
- **One bolted joint in contact gave the same bytes on both platforms, with the shim and without:** its text results, and all 30,669 records of its restart file. That's one joint, its two meshes nearly matched, solved at three loads. The package's results for a joint differ between platforms in the fifth digit.
- **Two processors gave the same bytes on Linux,** an AMD EPYC 7763 in this run and an Intel Xeon 6975P-C in run 51693025771: the 54 studies and the joint. That was by chance and not a test of many. The Mac was an Apple M1.

### Does a study need the shim?

**No study of the first version's scope does, because of what its solve calls,** and not because the bytes agreed: a solve that calls no inexact math can't differ by it. A library put ahead of `libm` counted the calls and where each came from, on Linux:

| Solve | Calls |
|---|---|
| The 42 static studies, asked for movements alone | none. Writing the results file takes `atan` for π, and `log10` for how many digits a heading's time has: neither reaches a number the core reads |
| The 12 frequency studies | the same, and two constants, whatever is solved: atan(1), for π, and ARPACK's limit on what counts as 0, 2⁻⁵³ to the double nearest 2/3 |
| The joint in contact, asked for stresses | `pow` 576 times, of how many points a contact face has, in a sort (`bsort_`): **an argument that changes with the study.** Besides, what a static one does, and the error estimate's `cos` and `atan2` |

**The two constants are the same double from any sound library.** Worked by hand to 90 digits, the first lies 0.276 of a unit in the last place above `0x1.921fb54442d18p-1`, and the second 0.230 above `0x1.965fea53d6e46p-36`, so a library gives another double only if it errs by more than 0.72 of a unit there. macOS's calls weren't counted: the source is the same, and there the bytes are the evidence.

**CalculiX's own test decks bear it out.** All 643 were solved on both platforms without the shim, and ended alike: 633 with exit 0, and ten not, for want of a file: four read results CalculiX ships, which our script left out, and six what another deck writes. The text results of the 632 that said they finished, compared whole:

| What the solve calls | Decks | `.dat` alike | `.frd` alike |
|---|---|---|---|
| No inexact math but those constants, the headings', and the error estimate's | 296 | **296** | **296** |
| Some | 336 | 304 | 319 |

- **The first row** has 225 decks with a static step, 20 with frequencies, 34 with contact, 34 with dynamics, 21 with heat, and 7 with a preloaded bolt.
- **The second row is what would bring the question back.** 46 of its decks differ in one file or both. Read from ccx's source and those decks, these call sines or powers as they solve: large-strain plasticity, creep, rubber, contact (28 of the 74 decks with it: an exponential pressure, nodes against faces, or faces with many points to sort), cyclic symmetry and gyroscopic loads, modal and steady-state dynamics, radiation in a cavity, rigid bodies, some shells and beams, directions given by a rotation, flow networks, and crack growth.
- **These call none,** with nothing of that list beside them: gravity, a steady spin, given temperatures, heat flow, small-strain plasticity without creep, prestress, and buckling, but for ARPACK's constant. A nonlinear step that needs many iterations calls `log` to guess how many are left (13 decks).

**So the shim is left out, for static and frequency studies** (Fable for the maintainer, 24 December 2026, on these measurements, his veto open). The merged design and roadmap still have it linked in (docs/design/simulation.md, section 4; docs/roadmap/simulation.md, SIM.1). The pull request that builds SIM.1 changes both, and brings what takes the shim's place:

- **Each deck's calls are counted,** by `math_calls.py`, seconds a deck, on Linux. A call from any routine but those of the constants and the headings fails, and a study of a new kind goes through it before it's offered.
- **The two constants are held to those doubles on both platforms,** and what the program asks of the platform's library to a fixed list.
- **A kind whose solve calls more isn't offered inside invariant 5 on this build.** Agreeing on the machines tried isn't enough, since glibc picks its code for these functions by the processor. The maintainer would choose: the shim linked in, with its file's licence, or that kind outside the invariant. **Contact is such a kind.**

**So invariant 5 can hold for a study's solve, and we recommend that it does,** for linear static and modal ones: the build from source, on one thread, on the platforms Silico checks. The render worker's way out, a rule that nothing it returns reaches a result, isn't needed. What it takes:

- **The same mesh, to the bit.** ccx gives each deck one answer, and a last bit of a node's place gives another deck. That's the mesher study's question.
- **A reference, as the other solvers have.** 54 studies agreeing is strong evidence and not proof: OCCT's stress test has hundreds, for good reason. Their digests in a file, checked on both platforms' CI, are the start of one.
- **Both compilers pinned,** clang and gfortran, and ccx's calls of the platform's math held to those known, as above.
- **Words in ARCHITECTURE.md, which are the maintainer's to agree.** The recipe's fourth rule links the shim into every worker, and fails a build that asks the platform for inexact math. It would have to name ccx as outside it, with what stands in its place, above. And its compilers would gain gfortran.
- **Contact outside it.** Its solve calls the platform's `pow` with an argument that changes with the study. One bolted joint gave the same bytes on both platforms, with the shim and without, and that's all we know of a joint like Silico's. With the package, contact turns a last-bit difference into the fifth digit (measured in the bolted joint's study, docs/study/simulation-bolted-joint.md, which follows this one), so there a difference of any size would show.

## 3. Are they right?

Every answer is by hand, or a benchmark's published value. The numbers below are Linux's at one thread. All 110 values checked came out the same at every thread count, and on macOS, to the six digits ccx prints, but for one: a free plate's rigid motions, whose frequency should be 0 and is some 10⁻⁵ Hz.

**C3D10, the second-order tetrahedron a mesher would give, coarse to fine:**

| Case | Answer | Error, by mesh (nodes) |
|---|---|---|
| Patch test: a distorted block moved as a linear field | σ = 2000, τ = 400 | exact, but for the rounding below |
| Bar, 100 × 10 × 10, 100 MPa | 0.047619 mm; σ = 100 MPa | exact, the same |
| Cantilever, 100 × 10 × 10, 1 kN, ν = 0: tip | 1.91619 mm, with shear | −0.16% (189), −0.02% (1,025), −0.01% (6,561), −0.00% (46,529) |
| The same: stress at the root | 600 MPa | −1.9%, +0.5%, +1.8%, +2.7% |
| The same: stress one depth from the root | 540 MPa | +1.4%, +0.5%, +0.12%, +0.03% |
| Cantilever, ν = 0.3: tip | 1.91962 mm, with shear | −2.4%, −1.1%, −0.8%, −0.7% |
| The same: stress at mid-length | 300 MPa | +2.6%, +0.8%, +0.2%, +0.05% |
| The same: stress at the root | none: singular | 634, 613, 657, 748 MPa, and rising |
| Thick cylinder (Lamé): bore's movement | 0.00907937 mm | −0.24% (225), −0.05% (765), −0.01% (2,805), −0.00% (10,725) |
| The same: hoop stress at the bore | 166.667 MPa | −2.5%, −0.9%, −0.3%, −0.08% |
| Cantilever's first frequency (Timoshenko) | 828.94 Hz | +1.5%, +0.7%, +0.5% |
| NAFEMS LE10, thick plate: σyy at D | −5.38 MPa | +0.4% (315), +2.0% (1,105), +1.5% (7,425), +0.8% (54,145) |
| NAFEMS FV52, free plate on its lower edges: mode 8 | 193.59 Hz | +0.03% (1,445), 0.00% (5,445) |
| The same: modes 4 and 7, the least and the most off of the six that load the edges | 45.897 and 167.89 Hz | −3.9%, −5.2% and −3.5%, −6.7% |

- **Where a beam is a beam, it converges to beam theory.** With ν = 0.3 the tip settles 0.7% stiffer than the formula, since a wall that holds the whole section also stops it from thinning, which the formula leaves out. With ν = 0 there's nothing to stop, and it settles on the formula to four digits (1.91611 mm against 1.91619).
- **The stress at a clamped corner has no answer, and past the coarsest mesh it grows with every refinement:** 748 MPa on the finest, where the formula says 600. It's elasticity's, not ccx's, and every solver shows it. (With ν = 0 the root reads 2.7% high and still climbs, far more slowly: the wall keeps shear from warping the section.) A workspace that reports the greatest stress has to say when it's at the edge of a support.
- **FV52's supports are lines under a solid,** which have the same trouble: the six modes that load them drift down as the mesh is refined, away from the benchmark's reference. Mode 8, which doesn't, agrees to five digits. LE10 and the cylinder are the better golden cases, though LE10's error in C3D10 only shrinks from the second mesh on.
- **Supports at an angle work, and so do their reactions.** A block pushed down a 30° slope against a stop, each support in a system turned with the slope (`*TRANSFORM`), pushes back with 866.025 and 500.000 N, as statics says. `RF` is in the global system in the results file, and in the node's own in the printed one. A load on a turned node has to be given in the node's own system too.
- **A part nothing holds has the right frequencies, however small it is.** A free 100 × 10 × 10 mm bar gives six frequencies of nothing, under 0.02 Hz, then 5,138.2 Hz twice on the finest mesh, where Timoshenko's beam has 5,134.9, and 13,385 where it has 13,356.8. A limit on those six in Hz wouldn't do: a 0.1 mm cube's come to as much as 1.3 Hz, where its seventh is ten million times that. Nor would a tight one against the seventh: a thin strip, 1000 × 10 × 1 mm, has six of up to 0.007 Hz and then its first real mode, 5.3167 Hz where a beam's formula has 5.3166, so a thousandth of it. ccx solves for eigenvalues, which go as the square, and there the strip's six are within 2 × 10⁻⁵ of its seventh, the most of any part tried. ccx looks for modes near an eigenvalue of 1 whatever the part (`sigma`, `arpack.c`), which ought to be lost in rounding for a small stiff one, whose own are 10⁹ and up. It wasn't, or barely: a free cube of 0.1 mm came out right as given, and so did the bar at every density from its own divided by 10¹² to its own multiplied by 10⁸. The most any of them moved was 2 × 10⁻⁴: of the 10 mm cube's modes that nearly coincide, some came out that much low as given (199,690 Hz for 199,730), and together once its density was multiplied by 100 or more (runs 51682038370 and 51687486952; the thin strip, and the rubber one below, 51693025771 and 51704458497).
- **A soft and heavy enough part has the wrong ones, with nothing said.** ccx gives the modes *nearest* an eigenvalue of 1, which is 0.16 Hz, and not the lowest. The same bar with its density multiplied by 10¹² has its first modes at 0.005 Hz; ccx skipped them, and gave 14 much higher ones, exit 0. At 10¹⁰, asked for 8, it left out three of the six rigid motions. It needn't be free: a rubber strip held at one end, 400 × 20 × 1 mm, bends first at 0.0304 Hz, and asked for one mode ccx gave its second, 0.1908. So whether or not Silico scales a density to help ccx, it has to check the greatest eigenvalue that comes back (section 4): over 10, every row we solved had the lowest modes and left none out, scaled or not, each right to the 2 × 10⁻⁴ above.
- **C3D20R, the 20-node brick, agrees as well** (the cylinder's hoop stress −1.7% to −0.08%, LE10 −1.6, −3.5, −1.6, and −0.4%), so what's left is the mesh's.
- **C3D4, the first-order tetrahedron, is wrong in the way that looks right.** The same cantilever's tip moves 65% too little on a coarse mesh and 21% too little on a finer one, so it's 2.8 and 1.27 times as stiff as it should be, and its stresses are 74% and 31% low. Silico shouldn't offer it.
- **ccx rounds the stresses it prints at the nodes.** It carries them from the integration points by constants kept to three to five decimals (`extrapolate.f`), whose rows add up to 0.99999 for a C3D10 and 0.99996 for a brick. So a stress that is exactly 100 MPa prints as 99.999, or 99.996. That's 10⁻⁵ for the elements Silico would use, and it's in the results file whatever its format. The stresses at the integration points have no such error (the patch test's are 2000 and 400 to all seven digits, in all five kinds of element), and the core could do its own averaging from them.

## 4. How it fails

`edges.py` gives ccx a 10 mm steel cube with one thing wrong at a time: 49 decks, and two sound ones to compare, then circumstances (no disk, no memory, killed). Exit codes and messages were the same at every thread count, and on macOS except where the table says.

**ccx's exit code says when it stopped, not whether it succeeded.** 0 with "Job finished" came back for a body flying off to 10¹³ mm, for stresses that are all NaN, and for results cut short by a full disk.

### It stops, and says why

| What's wrong | How it ends |
|---|---|
| No material, no section, no stiffness, E ≤ 0, ν = 0.5, no density for a modal study | exit 201, `*ERROR reading …` on stdout |
| A load or an element naming a node or set that isn't there; a load that isn't a number | exit 201, `*ERROR reading …`, with the card |
| An element inside out (C3D4, C3D8) | exit 201, `*ERROR in e_c3d: nonpositive jacobian`, with the element |
| A solver it wasn't built with | exit 201, `*ERROR in linstatic: the PASTIX library is not linked` |
| No deck, an empty one, a name past 127 letters, a directory it can't write | exit 201, `*ERROR in …` |
| Out of memory | exit 16 with `*ERROR in u_calloc`, or exit 255 with `ALLOCATE failure` on stderr, from SPOOLES |
| NaN in a coordinate or in E | exit 255 and nothing on stdout: `matrix found to be singular`, in `spooles.out` |
| Killed (`SIGTERM`, `SIGKILL`, `SIGINT`) | dies by that signal, gone in 4 to 26 ms, its files left behind |

`ccx -v`, which only prints the version, also exits 201.

### It says it finished, and it's wrong

Each of these exits 0 and prints "Job finished", with no `*ERROR`, and no `*WARNING` unless the table gives one.

| What's wrong | What comes back | What gives it away |
|---|---|---|
| Nothing holds the body, or a part of it, or it can turn | Movement of 10¹⁰ to 10¹³ mm, and stresses that can look ordinary: 97 to 540 MPa on the small meshes, 5,700 and 17,900 on one of 9,261 nodes | The balance, below; the movement |
| The same, by an iterative solver | 6 to 11 s on eight nodes, 6 × 10¹⁶ mm and more | The same |
| Nothing holds it, but the loads cancel; or it's held in z alone and pulled in z | The right stresses, and a movement with an arbitrary rigid motion in it | **Nothing** |
| A second-order element folded: two corners swapped, or a midnode 4 mm out of place on a 10 mm edge | Movement 1.09 and 1.29 times what it should be, all in balance | **Nothing** in the results, which look right: ccx checks the Jacobian at four points inside, where it's positive. At a corner it's negative (−1.0 and −0.6 of a sound element's) |
| Two of a brick's corners in one place | The answer for that shape | Nothing |
| A NaN or infinite load, or one past a double | A complete results file of NaN stresses, with movements of 0 | Values that aren't finite |
| **A number of more than 20 characters** | Read as its first 20: `1.234567890123456e-05`, 21 characters, as 1.234567890123456 | Nothing in ccx's words; the balance |
| A misspelled card | The card is skipped: no load, and zeros everywhere | `*WARNING in calinput. Card image cannot be interpreted` |
| A misspelled option, or an unknown solver | The option is skipped, and the default solver used | `*WARNING reading *STATIC` |
| `250,5` for 250.5 | Read as 250 | Nothing |
| No `*END STEP`, no step, or a deck cut short | A results file with an end and no results | The missing results |
| **The disk fills up** | A results file cut short, or empty; ccx doesn't check its writes. (On macOS, with no byte left, exit 201) | No end mark (`9999`) |

### What can be told apart

A balance is the strongest check there is on a static solve, and it's cheap. `RF` gives each node's total force, loads and reactions together (the 2.24 manual, "Forces obtained by selecting RF"). So at a node nothing holds it must equal the load put there, and over the supports, less the loads put there, it must equal and oppose all the loads.

| Of the load | Largest miss at a free node | Miss over the supports |
|---|---|---|
| Sound solves, 8 to 46,529 nodes, from the text's six digits | up to 3.3 × 10⁻⁷ | up to 3.1 × 10⁻⁵ |
| From doubles, a bar 10 times as long as it's deep (1,025 nodes) | 2.7 × 10⁻¹² | 3.3 × 10⁻¹² |
| From doubles, one 100 times as long (5,025 nodes) | 6.9 × 10⁻⁹ | 9.1 × 10⁻⁸ |
| A second body nothing holds | 1.5 × 10⁻³ | 1.0 × 10⁻³ |
| One body nothing holds, or free to turn | 0.04 to 2.7 | 1.0 to 4.3 (1 by definition where there are no supports) |
| The 21-character load, against the one asked for | 2.5 × 10⁴ | 10⁵ |

- **What six digits miss by goes with what the supports hold, not with the load.** A slender part's supports push and pull far harder than its load. Added up without their signs, the forces that hold the bar 10 times as long as it's deep come to 25 to 49 times its load, by the mesh, and those of the one 100 times as long to 306 times.
- **What doubles miss by is rounding, and that grows with how slender the part is:** ten times the length, and the miss is thousands of times larger. The part moves far under a small load, so its forces are small differences of large ones. Doubles are still what the core should ask for (section 6), but **no fixed limit fits every part.** One of 10⁻⁹ of all the supports hold passes that long bar three times over, and we'd expect a thinner part to fail it though it's sound. So the limit is worked out in each part, below.
- **A pressure and a weight balance as well, once the core knows what they come to at each node.** From the text, the bar pulled by a pressure misses by 1.0 × 10⁻⁶ over its supports, and the one bent by its own weight by 1.6 × 10⁻⁶.

### How close is close enough

**In doubles, the limit is worked out from the arithmetic, force by force,** as the design has it (docs/design/simulation.md, 7.4), since what one part misses by says nothing of a thinner one. A node's force is a sum of many products that mostly cancel, of its elements' stiffness and their nodes' movements. R is what rounding is worth in that sum: 2⁻⁵² of all that's added up, taken without signs, for the movements and for the shape, and of the load put there. The design refuses a miss of more than 16 R, a part where rounding comes to more than 10⁻³ of its load in all, and a held node that moves. The 16 is a margin over R, and it does come from a measurement: it's the least power of two at least eight times the worst miss of a sound solve, which was 1.9 R in the design's emulation of ccx. The design left both numbers to ccx's own solves to try.

`check.py`, `measure.py studies`, and `thin.py` judge by that, along each axis, at every free node. They judge the supports' total too, which the design shows and leaves unjudged, since it's the sum of the same misses. It's allowed 16 times the root of the sum of every node's R squared, as roundings that have nothing to do with one another add. Each is judged twice, on the forces ccx gives and on those its movements come to, worked again by the design's formulas. The worst of both, from the build without the shim, is the same on both platforms (run 51729627711; and run 51735608270, on Linux, with the scripts as they are now):

| Held at one end, pushed at the other | Largest miss at a free node | Miss over the supports | What rounding is worth, over the load |
|---|---|---|---|
| The bar 10 times as long as it's deep | 0.34 R | 0.02 | 6 × 10⁻¹¹ |
| The one 100 times as long | 0.51 R | 0.16 | 1.8 × 10⁻⁷ |
| 12 of section 2's blocks, whose loads are all at nodes | up to 0.67, the worse of the two | | |
| A stout block, 60 × 40 × 30 mm, 819 to 40,425 nodes | up to 0.90 R | up to 0.34 | up to 7 × 10⁻¹³ |
| Strips 300 to 1,000 times as long as they're deep, 3,267 to 20,485 nodes, some a metre from the origin along each axis | up to 0.87 R | up to 0.89 | up to 4.3 × 10⁻⁴ |
| A strip 2,500 times, 500 × 10 × 0.2 mm, 3,015 and 10,827 nodes | up to 0.63 R | up to 1.52 | 0.007 to 0.018, so refused |

- **16 stands, so far.** The worst miss of these at a free node is 0.90 R, under the emulation's 1.9. It grows with the mesh: the stout block's was 0.41, 0.56, and 0.90 at 819, 5,525, and 40,425 nodes. The emulation went to 77,531, and nothing larger has been tried, nor a long part held all round. A miss of ccx's above 2 R would raise the 16.
- **So does 10⁻³.** With ν = 0 a thin beam's formula is exact enough for these strips. Those the limit lets by move by the formula's to within 3 × 10⁻⁴, and the one it refuses is 2.2% and 2.5% out, on two meshes.
- **It refuses small mistakes.** ccx solved the two bars with one number changed, and its answers were judged as if to the right deck. On the first, a load 10⁻⁸ too great misses by 124 R, and so does a modulus. On the long one, 10⁻⁵ too great misses by 77. The node that moves furthest, put a 10¹²th further on, misses by 163 on both. A wrong modulus shows only in the forces worked from the movements, since ccx's own forces balance whatever it solved.
- **It can't see one smaller than rounding:** under about 1.3 × 10⁻⁹ of the load on the first bar, and 2 × 10⁻⁶ on the long one.

### The checks

**So a solve counts only if all of these that fit its study hold,** and each is the core's to check:

1. Before it starts, since ccx won't say. In a static study, every separate body is held against all six motions (docs/ports/fem.md, question 13, has the rule); a modal study may leave a part free. In both, every element's Jacobian is positive at its corners and midnodes too, not only inside; every number is finite, and is written in 20 characters or fewer.
2. ccx exited 0 **and** said "Job finished".
3. Its output has no `*ERROR` and no `*WARNING`. None of section 3's cases, static or modal, gives a warning (run 51666150508), so for those studies any warning is a fault. (Contact prints one of its own on a sound deck.) 212 of the 215 places where its C code exits with 0 have just printed an `*ERROR`.
4. The results file has its end mark, every result asked for, and every node once in each.
5. Every value is finite, and in a static study no node moves further than the part is long. A linear study that moved it so far would mean nothing even if it were solved rightly.
6. In a static study, the forces balance, in doubles: at every free node and over the supports, to 16 times what rounding is worth there, and what it's worth in the whole part is under 10⁻³ of the load. No held node has moved: without that, a support ccx let go of passes the rest.
7. In a modal study, the greatest eigenvalue found is over 10 (0.5 Hz), or a lower mode may have been passed over. In principle 2 is enough, since a rigid motion's 0 is 1 away from the 1 that ccx looks near. In practice one case lost a rigid motion at 2.04, and none did at 2.64 or more. A part nothing holds should also begin with six rigid motions, each one's eigenvalue, either side of 0, under 10⁻⁴ of the seventh's. That's a hundredth in frequency. We chose that after a tighter limit, 10⁻⁸, had refused a sound thin strip, whose own came to 2 × 10⁻⁵ (section 3; run 51693025771). We'd expect one a third as thick to come to ten times that, and be refused by this one. So no fixed limit will do, and the design's section 9 has the rule to use, worked out from what rounding is worth in each shape.

Anything else is an error, and ccx's own words are its evidence, never its message. Its messages are good enough to tell these apart: a bad deck (exit 201), a singular matrix (exit 255 and `spooles.out`), out of memory (exit 16, or 255 with `ALLOCATE failure`), killed (a signal). A deck Silico wrote should never give the first, so that one is a bug in Silico.

## 5. Speed and memory

Two shapes in C3D10, clamped at one end and pulled at the other. **The block** is a solid cube, the most a direct solver has to fill in for its nodes. **The wall** is square and two elements through, nearer a bracket or a housing. Seconds of the whole run and its peak memory, for conda-forge's package on hosted Linux runners with 4 CPUs and 16 GB, where each run could take 14 GB. The build from source, on one thread, was as quick on LE10 (section 1), and its speed wasn't measured further. PaStiX's column is another build on another runner (section 1), so read it as roughly so.

| Nodes | SPOOLES, 1 thread | SPOOLES, 4 | PaStiX, 1 thread | PaStiX, 4 | Conjugate gradients, Cholesky | The same, scaling |
|---|---|---|---|---|---|---|
| Wall, 10,125 | 1.2 s, 0.14 GB | 0.9 s, 0.23 GB | 1.3 s, 0.25 GB | 0.9 s, 0.26 GB | 1.9 s, 0.04 GB | 3.1 s, 0.04 GB |
| Block, 9,261 | 2.3 s, 0.18 GB | 1.6 s, 0.33 GB | 0.9 s, 0.29 GB | 0.7 s, 0.29 GB | 1.0 s, 0.04 GB | 0.8 s, 0.04 GB |
| Wall, 99,405 | **30 s, 1.8 GB** | 20 s, 3.1 GB | 16 s, 2.9 GB | 10 s, 2.9 GB | 131 s, 0.3 GB | 284 s, 0.3 GB |
| Block, 103,823 | **289 s, 4.5 GB** | 180 s, 8.4 GB | 45 s, 5.6 GB | 27 s, 5.6 GB | 21 s, 0.4 GB | 21 s, 0.4 GB |
| Wall, 496,125 | 314 s, 10.8 GB | out of memory, 188 s | out of memory, 150 s | out of memory, 140 s | not done in 2,400 s | not done in 2,400 s |
| Block, 493,039 | not tried | out of memory, 280 s | out of memory, 166 s | out of memory, 149 s | 138 s, 2.0 GB | 168 s, 2.0 GB |

And on macOS, an M1's 3 CPUs and 7 GB (the package, run 51666150753):

| Nodes | SPOOLES, 1 thread | SPOOLES, 3 | Conjugate gradients, Cholesky |
|---|---|---|---|
| Wall, 10,125 | 1.2 s, 0.24 GB | 0.8 s, 0.27 GB | 2.9 s, 0.08 GB |
| Block, 9,261 | 2.0 s, 0.33 GB | 1.2 s, 0.37 GB | 1.2 s, 0.09 GB |
| Wall, 99,405 | **24 s, 2.5 GB** | 16 s, 2.6 GB | 158 s, 0.5 GB |
| Block, 103,823 | **242 s, 5.4 GB** | 161 s, 5.1 GB | 28 s, 0.6 GB |

- **The shape decides, more than the count.** The same 100,000 nodes take SPOOLES ten times as long in a cube as in a wall. So a limit in nodes would be wrong both ways; the matrix's fill, or a table by shape, is what tells.
- **SPOOLES's threads buy little and cost memory:** 1.5 times as fast on four, at nearly twice the memory. The 500,000-node wall solves on one thread and doesn't fit on four.
- **PaStiX on one thread is quicker than SPOOLES on four** from about 50,000 nodes: LE10's 54,145 nodes took it 14 s, against 41 to 45 for SPOOLES on one thread and 32 on four (section 2's runs).
- **The iterative solvers are the only ones that take a 500,000-node solid in 16 GB,** and they do it in two or three minutes. But they need the body to be stout (179 iterations for the cube, 2,514 for the wall at the same count, and no end in 40 minutes for the bigger wall), and their stresses are off by up to 2.5 × 10⁻³ of the peak.
- **Threads hardly help the iterative solvers,** so those columns are at one thread, but for the last two rows, at four.
- **On macOS SPOOLES is a little quicker and the iterative solver a little slower,** and the shape of the table is the same.
- **The files:** at 500,000 nodes the deck is 51 to 57 MB and the results 145 to 152 MB of text.

**What a user would meet:** a first study at 10,000 to 50,000 nodes is seconds to a minute; 100,000 is half a minute to five; 500,000 as a thin wall is five minutes and 11 GB. A solid block of 500,000 wasn't tried on one thread, but the block of 103,823 took 4.5 GB, and four threads ran out at 14, so we don't expect a direct solver to manage it in 16 GB.

## 6. How it should run

**Recommendation: a worker, `silico-simulation-worker`, started for each solve, which starts `ccx` as a program of its own in a private directory.** It's the STEP worker's arrangement (`silico-core/src/step_worker.rs`), with one more process under it.

The other two ways:

- **Linked into a worker, as PlaneGCS is.** ccx is a program, not a library: 1,200 places in it end the process, its state is global, and its results are files. A worker would have to be thrown away after each solve all the same, and it would have to be Silico's own code combined with GPL code whose version is in doubt (section 1). It gains nothing.
- **Started by the core itself.** One process fewer, and killing it is direct. But when the app dies, nobody stops ccx: it was still running a second after its parent was killed. A worker can, once it watches its socket (below).

How each of the rules is met:

- **What crosses the socket.** Numbers, not text: the mesh's nodes and elements, the material, the supports and the loads, as typed values. The deck is written from them by code that can only write a deck, and no text of the user's or an agent's reaches it. That matters, since `*INCLUDE` reads any file, and a misspelled card is skipped with a warning. (docs/ports/fem.md, question 5, would have the core write the deck and send it whole. Either keeps users' text out; the core's writing it makes the deck testable with no worker, and easy to show.)
- **The directory.** ccx writes fixed names into its working directory (`spooles.out` and others), so two solves can't share one. The worker makes a new one for each, readable by the user alone, runs a deck with a fixed short name, and removes it whatever happened. The core removes one a killed worker left.
- **The environment.** Cleared, then `OMP_NUM_THREADS`, `CCX_NPROC_EQUATION_SOLVER`, `CCX_NPROC_STIFFNESS`, `CCX_NPROC_RESULTS`, and `OPENBLAS_NUM_THREADS`, each set to 1 (section 2). Unset, ccx uses one thread too, but it reads whatever the user's own environment has.
- **Cancel, and killing.** ccx dies at once from a signal and holds nothing worth saving. But the core kills a worker by its own process ID (`worker.rs`), and ccx outlives a parent killed so. **The worker needs a process group of its own, and the core kills the group:** done that way, ccx was gone with it.
- **When the app dies: two things no worker does yet.** `silico-worker` reads its socket only between requests (`serve_within`), so a worker waiting for ccx wouldn't see the app go. It needs a thread that watches the socket while ccx runs, and kills ccx when it closes. And the socket's descriptor would pass to ccx, which would hold it open after the worker had died, so that the core saw no close until its own time ran out. The worker has to close it in ccx when it starts it.
- **Progress.** Through a pipe, nothing useful: ccx's lines sit in its buffer, and all those after "Static analysis was selected" came at once when it ended. Given a terminal instead, each came as it happened, but the factorization is one silent stage, 62 of the 64 seconds of a 50,000-node cube. So a solve's progress is its stages (meshing, assembling, solving, reading) and the time elapsed, not a percentage, and the worker needs a pseudo-terminal to know even that.
- **Time.** A direct solve ends; how long it takes follows from the mesh (section 5), so the core can refuse one that won't fit before starting it, and give the rest a limit from the same table. The iterative solvers may take up to 5,000,000 iterations, and don't end in reasonable time on a body nothing holds.
- **Memory.** The same table. ccx says so when it's refused memory, as it was under these runs' limit. Without a limit we'd expect the system to give it and then swap, or kill it (a `SIGKILL` nobody sent), so the worker should set one.
- **What comes back.** The displacements, the stresses, and the forces, with how ccx ended and what it said. ccx can write them as doubles, in a binary form of the same results file: `*NODE OUTPUT, DOUBLE` in place of `*NODE FILE`, and `*ELEMENT OUTPUT, DOUBLE` in place of `*EL FILE`. The displacements so written are ccx's own to the last bit (all 1,025 nodes of the cantilever, against its restart file), and with the forces the balance closes to rounding (section 4). The restart file holds no forces to compare. The stresses come the same way, and are the text's to its last digit. Asking for stresses brings a result nobody asked for, `ERROR`, ccx's estimate of the stress's error in percent, unless `NOE` is asked for too. The layout is written down nowhere but in ccx's source; `read_frd_doubles` in `tests/simulation/fea.py` reads it. The stresses at the integration points aren't in that file in either form: they come as text by `*EL PRINT`, with 7 digits (in the order xx, yy, zz, xy, xz, yz, where the results file has xy, yz, zx), or in full from the restart file, whose layout is private to a version. The worker decides nothing: section 4's checks are the core's.

## 7. Recommendation

**Use CalculiX 2.24, built from source, with SPOOLES, on one thread, as a program of its own under a worker started for each solve.** Linear static and modal studies, in C3D10.

- **From source, not from conda-forge.** The package gives the same answers, and is the way to start. But its results may depend on the processor through OpenBLAS, it holds Silico to conda-forge's timing for a program whose source has already been replaced in place once, and it can't be put under the recipe. The build costs a minute or two and a pinned gfortran.
- **SPOOLES, not PaStiX or an iterative solver.** It's the one that is right for every study tried and repeats to the bit. PaStiX is 2 to 6 times faster at 100,000 nodes, and is worth a second look when a user's studies are too slow, once somebody has built it from source on both platforms and its modal results are right. The iterative solvers' stresses are off by up to 2.5 × 10⁻³.
- **One thread.** On four, the package's SPOOLES is 1.5 times as fast for twice the memory, and never gives the same bits twice.
- **By the recipe's compilers and flags, on each platform's own math library, and inside invariant 5,** for static and modal studies on a mesh that repeats, held by the calls their solves make and by a reference file (section 2). Not contact.
- **C3D10 only.** Not C3D4, whose movement came 21 to 65% short and looked fine.
- **Settle the licence of the scripts that build it before the build is given to anyone** (section 1).
- **The core judges every solve,** by section 4's seven checks. ccx's exit code isn't enough: it's 0 for a body flying off, for NaN, and for a full disk.
- **The core estimates the cost before it starts,** from the matrix and not the node count, and refuses what won't fit.

**What it would cost to be wrong about ccx:** little that lasts. Everything Silico-specific is the deck's writer, the reader, and the checks, and the document would say nothing of the solver.

## 8. Runs, and what wasn't measured

Every run was on GitHub's hosted runners, from a temporary workflow on this branch at the commit given, unless the table says it was another. The last four were on `spike/simulation-recipe`, which goes once this is merged. The first two of those show as failed: a fixed limit of 10⁻⁹ of the load, since dropped, refused the long bar's sound 6.9 × 10⁻⁹ (section 4), and in 51693025771 check 7's old one refused the thin strip. GitHub drops a run's log and files after 90 days, from 24 March 2027 on. The scripts here give most of the figures again. These wait for SIM.1 or the joint's study: ccx without the shim, the count of its calls, CalculiX's own decks, and the joint. PaStiX's, and `ERROR`'s, which `measure.py` no longer reads, are in the logs alone.

| Run | Commit | What it measured |
|---|---|---|
| 51643912430 | 43cc6ee4 | conda-forge's package on both platforms: the answers, repeatability, edges, and the platforms compared |
| 51651043831 | 8fb76807 | The same again on Linux, with the balances and more edges (its macOS job never got a runner) |
| 51646668928 | abbca223 | Speed and memory on Linux |
| 51648042036 | c3a55bb7 | The build from source on Linux, its answers and repeatability |
| 51650687084, 51653994838 | bb1ce235, ce882f62 | PaStiX builds that couldn't order a matrix |
| 51655794070 | cee8d57c | PaStiX: answers, repeatability, speed |
| 51660875699 | 9f474824 | Results as doubles, against the restart file |
| 51666150508 | d244a80e | Which sound decks give a warning: none |
| 51674156077 | 550b108f | Reactions on a slope, stresses at integration points and as doubles, and every case of section 3 again |
| 51666150753 | d244a80e | macOS: the package's answers, failures, and speed, and the build from source with its answers and repeatability, whose results were then compared with 51648042036's |
| 51682038370, 51687486952 | fc1a4723, e023405d | The frequencies of parts nothing holds, their density scaled (on a branch since deleted; `modes.py` is what it ran) |
| 51693025771 | f3f17f0d | Linux: the build from source without glibc's vector math, its answers, repeatability, failures, and frequencies, the 54 studies, and the joint in contact (its macOS job never got a runner) |
| 51704458497 | 7d82e77f | Both platforms. With the shim and without: the 54 studies and the joint. With it: the answers, failures, frequencies, and macOS's repeatability. Without it: CalculiX's own 643 decks, and on Linux what a solve calls of the platform's math |
| 51729627711 | 7ab830cc | Both platforms, without the shim: the balance in what rounding is worth, on section 3's decks, the 54 studies, and thin parts |
| 51735608270 | f0bf2283 | Linux, without the shim: `check.py`, the 54 studies, `thin.py`, and `modes.py` as they are here |

**Not measured, and worth knowing before the design relies on it:**

- **A modal study of a preloaded part.**
- **Whether a mode can be missed among several that nearly coincide.** ccx has no check for one, and section 4's seventh doesn't look for it.
- **Windows.** The package is there; nothing here ran it.
- **More than two processors of one platform,** and those two by chance (section 2). The runs land on whatever GitHub gives.
- **What macOS's solves call of its math library.** Linux's were counted.
- **More than 16 GB,** or a mesh of a real part: every mesh here is a mapped one, more regular than a mesher's.
- **The estimate of cost from the matrix's fill,** which section 5 calls for. Nobody has written it.
- **Heat, plasticity, large movement, and shells.** Out of the first version's scope.
