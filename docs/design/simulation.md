# Design: simulation

**Status: a design, for review. It changes the document's format, so every choice marked FORMAT is for the maintainer's veto;** Fable decided them on 2026-12-24 (section 19). Nothing here is built, and nothing here is in the app: the workspace waits for the prototype (#782) the maintainer approves. The steps are in docs/roadmap/simulation.md.

A study says how one body is held and loaded, and answers how far it moves and how hard it's stressed: a linear static stress study first, then its natural frequencies. CalculiX's solver, `ccx`, does the solving, as FreeCAD's module has it do. Contacts and bolted joints come later, and section 14 says where they fit.

**Two questions are Trevin's alone,** since each changes an invariant of ARCHITECTURE.md:

1. **Invariants 6 and 7: a study stands beside the timeline** (section 1.1). Nothing of the format is built before he agrees. The board's report `beside-the-timeline` asks him, for joints and an assembly's instances too, in these words:

   > 6. **Documents are git-native text.** The file stores the feature timeline (in an assembly, its instances instead), any parameters and materials, and what stands beside the timeline: joints and studies. It never stores B-rep, a mesh, or a study's results: those are rebuildable caches and are never committed. No LFS.

   and one sentence at the end of 7:

   > An instance, a joint, or a study isn't a feature: it reads finished bodies, makes and changes none, and no feature reads it.

2. **Invariant 5: whether a study's mesh and its solve must be the same to the bit on every platform** (section 15). It can't be answered yet, because the solver built from source hasn't been compared between Linux and macOS. **This design holds if the answer is no.** If it's yes, only the reference file changes.

**Some numbers here aren't measured.** Each is marked **W** and a number, and section 18 says what it waits for and what it could change. No rule waits on one, only its constant.

The sources: docs/ports/fem.md (*the port note*, and its question numbers); docs/study/simulation-ux.md (*the UX study*, U1 to U14); the prototype's SIMULATION.md (#782); docs/study/simulation-solver.md (branch docs/simulation-solver, *the solver study*) and the mesher study (branch docs/simulation-mesher), neither finished; docs/design/quantities-and-materials.md (#794, *the materials design*), which owns forces, stresses, and materials; docs/design/bolted-joints.md (#799, *the joint design*); docs/roadmap/m8-assembly.md (#787); and *the tool ruling*, Fable's of 2026-12-24 on the MCP tool list.

**The running example** is M4.9's bracket (crates/silico-cli/tests/bracket/spec.md) in EN AW-6082-T6, 70,000 MPa and 0.3, held by its back and pushed down by 500 N on the flat top of its base. The base is 60 × 40 × 5, the upright 5 thick and 50 high, the inside corner filleted at 5.

## 1. In the document (FORMAT)

```json
"studies": [
  {
    "id": "y0000001",
    "type": "static",
    "v": 1,
    "name": "Bracket under load",
    "bodies": ["p0000001"],
    "fixtures": [
      {"id": "00000001", "type": "fixed", "name": "Fixed 1", "faces": ["p0000001.pad.Face(G s0000001.sketch.Edge.e0000006)"]}
    ],
    "loads": [
      {"id": "00000002", "type": "force", "name": "Force 1", "faces": ["p0000001.pad.Face(G s0000001.sketch.Edge.e0000003)"], "force": 500, "share": "each", "along": "normal", "reversed": false}
    ],
    "mesh": {"size": {"type": "automatic"}}
  }
]
```

The other kinds:

```json
{"id": "00000003", "type": "roller", "name": "Roller 1", "faces": ["…"]}
{"id": "00000004", "type": "pressure", "name": "Pressure 1", "faces": ["…"], "pressure": 2, "reversed": false}
{"id": "00000005", "type": "gravity", "name": "Gravity 1", "acceleration": 9.80665, "along": "z", "reversed": true}
```

**1.1 `studies`, beside `features`.** A study makes no geometry, nothing is built from it, and it reads the finished body, so a place in the timeline would say nothing true.

- It comes last, after `joints`: `silico`, `units`, `naming`, `parameters`, `materials`, `material`, `features`, `joints`, `studies`. It's left out when empty, so every document written today keeps its bytes. `"silico"` stays 1.
- Studies are sorted by ID, as materials and joints are, so two branches that each add one conflict less often. The app lists them by name.
- `id` is 8 characters, unlike any feature's, material's, joint's, or other study's. `type` is `static` or `frequency` (1.6). `v` is the type's own, and covers its fixtures and loads, which have none.
- `studies` is refused in a document that holds `instances`, until connections exist.

**1.2 A study's keys,** in the order written:

| Key | | |
|---|---|---|
| `id`, `type`, `v`, `name` | required | as a feature's |
| `bodies` | required | exactly one ID: the feature the body starts at, as a body's material is kept (the materials design, 3.3) |
| `fixtures` | required | sorted by ID, `[]` for none |
| `loads` | required in a `static` study | the same |
| `modes` | required in a `frequency` study | 1.6 |
| `mesh` | required | 1.5 |
| `note` | optional | as a feature's |

- **`bodies` is a list of one,** so a study written today already has the form a study of two bodies will have. It names the start, not the last feature, because the start stays put while the body is worked on. Every read and error gives both, since `mass_properties` and `elements` name a body by its last.
- **The body's material is the body's.** A study neither stores nor overrides one (U3). An override can come later as a key.
- **A fixture's or a load's ID is unique within the study,** both lists together, as a sketch's points and constraints are. A path is `loads.00000002.force` or `fixtures.00000001.faces`, with the study's ID as the `feature`, in errors, `set_field`, and `diff` alike.
- **`name` is required on each,** filled by the adder with the kind and the lowest number not in use: *Fixed 1*, *Roller 1*, *Force 1*, *Pressure 1*, *Gravity 1*.
- **`faces` are stable names,** in the order given, one or more, each once. An unstable name is refused as a fillet's edge is. There are no edges and no points: a force on one has no finite stress under it (question 12).

**1.3 Fixtures.** `fixed` holds each face in all three directions. `roller` holds each face along its own normal and leaves it free to slide in its plane: flat faces only, at any slant. The word is half of SolidWorks' *Roller/Slider*; `slider` is another motion in the assembly plan (decision 5), so no document has one word with two meanings. The app's button reads *Roller* too, and its search finds it under *slider* and *frictionless support*.

**1.4 Loads.**

- **`force`** is in newtons, a number or an expression, above 0. **`share`** says how several faces take it: `each`, every face the whole `force`; or `total`, the faces between them, each by its area. `total` is SolidWorks' *Total* and FreeCAD's only meaning.
- **`along`** is one of:
  - `normal`: **into** each face, along that face's own normal; flat faces only;
  - `x`, `y`, or `z`: the model's axes, toward plus;
  - a flat face of the body, by stable name: along its **outward** normal, as a pattern's `along` reads one;
  - a `plane` feature's ID: along its normal as placed, as a draft's `neutral` reads one.

  With all but `normal`, every face listed takes its share in that one direction, a curved face too. `reversed`, always written, turns it round.
- **No straight edge,** though a pattern takes one: an edge's sense is OCCT's, an upstream edit can turn it round, and a study has no fingerprint to catch that. **No vector:** a force at an angle is two or three forces along the axes, or one along a plane.
- **`pressure`** is in MPa, a number or an expression, above 0, into each face at every point of it, curved faces too; `reversed` pulls. One spelling for each load: no negative number beside `reversed`.
- **`gravity`** acts on the whole body. `acceleration` is in m/s², a plain number above 0, always written. `along` is as a force's but not `normal`. Several gravities add, as FreeCAD's do (the port note, 3.6).
- `force` and `pressure` are the materials design's `Force` and `Stress`, so an expression's kind is checked as theirs is.

**1.5 The mesh.** `mesh.size` is `{"type": "automatic"}` or `{"type": "length", "length": 3}`, a number or an expression: the greatest element's size, in mm.

- `automatic` is max(∛volume ÷ 10, √area ÷ 50) of the body as its fingerprint measures it, worked on the core's `libm` and rounded once to the nanometre. For the bracket it's 2.747466 mm. The rule is the format's, so another rule would be another word (**W3**).
- It's written out, never a key left out, since a document says everything it means (D6). `mesh.size.type` alone can't be set, as `extent.type` can't.
- **No other size is the user's yet.** The least size, the elements a turn, and the growth are constants (section 5), and every read shows them. Sizes on named faces come later.

**1.6 A frequency study** has `type` `frequency`, no `loads`, and `modes`: how many frequencies above 0 Hz to find, a plain whole number from 1 to 100, which the adder fills with 8.

```json
{"id": "y0000002", "type": "frequency", "v": 1, "name": "Bracket's frequencies", "bodies": ["p0000001"], "fixtures": [], "modes": 8, "mesh": {"size": {"type": "automatic"}}}
```

A load that does nothing would be a document that says something untrue, and it would start to count the day a preloaded study is built. Refused now, it can arrive with one meaning. FreeCAD drops such loads with no word (the port note, 2).

**1.7 What the gate checks, and what the model checks.** **A study never stops an edit of the model.** The gate reads a study's text alone: its forms, ranges, counts, IDs unlike each other, and expressions. Whether a face, a plane, or a body is there is found at the rebuild, as a joint's walls are. One that isn't is the study's own `reference_broken` at its path, with candidates, never re-pointed. The study then can't run, and nothing else is blocked. `check` lists it, as it lists a joint's.

| What | Limit |
|---|---|
| Studies in a document | 100 |
| Fixtures and loads in a study, together | 1,000 |
| Faces in one fixture or load | 1 to 1,000 |
| `force` | above 0, at most 10⁹ N |
| `pressure` | above 0, at most 10⁶ MPa |
| `acceleration` | above 0, at most 10⁶ m/s² |
| `mesh.size.length` | above 0, at most what a length may be |
| `modes` | 1 to 100 |

**1.8 What isn't in the document:** any result, any fingerprint, a target safety factor, a probe, a colour range, a `suppressed`. A view is the client's, as the camera is.

What that gives up should be plain. A reviewer of a pull request can't see what a study came to without running it, or that a change moved a stress. A stored highest stress, checked as a fingerprint is, would show both. It waits on invariant 5's answer, and it would need invariant 6's words asked about again. After the first release it would also need a format version.

**1.9 What edits do to a study.**

| Edit | The study |
|---|---|
| `remove_feature` or `suppress_feature` on a feature a study names, by a face's maker, a plane, or a body with nothing left | Taken. Each place that named it is broken. The reply gains `broken`, a list of `{"feature": "y0000001", "field": "fixtures.00000001.faces.0"}`, found from the text |
| `remove_feature` or `move_feature` that changes where the body starts | `bodies.0` follows, exactly where a body's `material` does, and is listed in `rewired` |
| Any other edit that takes a face | Found at the rebuild |
| Unsuppressing, or undo | Whole again with nothing edited, and a kept result is current again |
| `set_field` with the study's ID | Any path; null removes a fixture or a load, and that path set to what `before` gave puts it back |
| `remove_feature` with the study's ID | Takes it out and answers with it, as `add_study` takes it back |
| `suppress_feature` or `move_feature` on a study | Refused: it has no place in the timeline |
| `rename_parameter`, `remove_parameter`, `parameters`' `readers`, and the sketch edits that list the names they touch | Read a study's expressions and names as any feature's |

FreeCAD and SolidWorks both let the edit through and leave the load dangling. A joint refuses instead, because its holes are what it is; a study's faces are only where it's applied, and a broken load keeps its value and its other faces.

## 2. What a force and a fixture are

**2.1 A force on faces.**

1. **Each face's share** is known before any mesh: the whole `force` under `each`, or `force` × its area over the areas' sum under `total`, by the kernel's true areas. The read states it.
2. **Each node's weight** is ∫N dA over the face's facets as they are, curved, by one fixed six-point rule of degree 4. On a flat facet that must give 0 at each corner and a third of the facet's area at each midnode (the port note, 3.4), and a test holds it there.
3. **Each node's force** is the share × its weight over the weights' sum, along the direction. So **each face's nodal forces sum to exactly its share,** to rounding, whatever the mesh's area. FreeCAD divides by the true area and integrates over the mesh's, so its force on a cylinder comes to 0.99715 of what was typed, at 12 elements a turn (the port note, 3.4). The line the force acts along is the mesh's and converges with it.

**A `normal` force on a face that isn't flat is refused.** It has no one direction, and on a whole hole it comes to nothing. The refusal hands over the pressure that does what was meant: 500 N over 314.159265 mm² is 1.591549 MPa. FreeCAD takes the first face's direction and says nothing. Allowing it later is free; the reverse isn't.

**2.2 A pressure** is ∫N p n dA over the facets, n dA from the facet's own two tangents, which the same six points integrate exactly. **Gravity** is ∫N ρ a dV over the elements, by one fixed rule of degree 5, scaled so the body's nodal forces sum to exactly its mass, as `mass_properties` gives it, × the acceleration. Both reach the deck as nodal forces the core worked out, never as `*DLOAD`, so the core knows the load at every node.

**2.3 Where fixtures meet.** A node on a `fixed` face is fixed, whatever else holds it. A node on rollers is held along every direction their normals span: one, a plane of them, or all three.

**2.4 Is the body held?** Worked from the fixtures alone, with no mesh, always on (question 13).

- With any `fixed` face, it's held. Otherwise let S = Σ n nᵀ over the rollers' faces, n each one's unit normal from the kernel. **A direction t is held when tᵀSt is more than 5 × 10⁻¹³,** which for two faces is more than 10⁻⁶ rad between them (**W6**). The free slides are S's eigenvectors at or under it, by a fixed number of Jacobi sweeps.

  | Directions held | Free |
  |---|---|
  | none | slides along X, Y, and Z; turns about X, Y, and Z |
  | one, along n | two slides across n, and the turn about n |
  | two | the slide along the line they share |
  | three | nothing |

  The table is exact because a face has area: one flat face stops the two turns that would tip it. It stops being true the day an edge or a point can be held.
- **Each free motion is named and is data:** *Slides along Y*, *Turns about Z*, *Slides along (0.8, -0.6, 0)*.

  ```json
  {"motion": "slide", "axis": "y", "direction": [0, 1, 0], "point": null}
  {"motion": "turn", "axis": "x", "direction": [1, 0, 0], "point": [18.0196, 20, 13.014]}
  ```

  `direction` is a unit vector whose first component that isn't 0 is positive. `axis` is given within 10⁻⁶ rad of one. `point` is the body's centre of mass. Where two slides are free: first each global axis in their plane, in x, y, z order; then the first of x, y, z that isn't along n, less its part along n; then n crossed with that. Slides come before turns.
- **A free motion refuses the run,** even where the loads cancel. `ccx` "finishes" such a solve: with 10¹⁰ mm of movement beside stresses that look ordinary, or with the right stresses and a made-up movement (the solver study, 4). There are no soft springs: an answer that rests on a spring nobody asked for isn't exact.
- **Normals are never snapped.** Two rollers closer than the limit are told so: *0.000003° from parallel, too close to hold p0000001 between them*.
- If any fixture has an error of its own, nothing is said of motions: the fixture's error is the cause.

## 3. What stops a run, and what only warns

**The cut:** `check` lists what the document says that's *false of the model*. What a run still *needs* is said by the study's own read. What a run *found* is said by its result. So a study half set up says nothing in `check`, and a part's check doesn't go red because someone began one.

The `study` read has one list of the first two, **`stops`,** with `stops_total`: the problems as `check` orders them; then the feature at fault where the body didn't build; then the needs, as material, fixtures, loads. `run_study` refused answers these same rows, and so does `export` of the deck. The rows are in section 10.

**Before a run, one warning:** `load_on_held_face`, a load on a face a `fixed` fixture holds, or a pressure or a `normal` force on one a roller holds. It does nothing there.

- **No load is a stop,** and so is one that can't act because every face it's on is held. FreeCAD allows it on purpose, but a solve of zeros reads as a part under no stress.
- **No yield strength isn't a stop or a warning.** The safety factor is null and says why (section 8).
- **Loads that cancel aren't warned of.** Every pressure vessel's do.

## 4. The core and the workers

Two workers are new. Each is started for one job and stopped after it, as the STEP worker is (`step_worker.rs`).

| Part | Where | |
|---|---|---|
| The study, its names, its check, every size, the mesh's checks and mending | Core | Invariants 2 and 3 |
| The mesh | `silico-mesh-worker`, a binary of `silico-kernel` | It reads the body with OCCT, and that crate is the only one that links it. It can crash, hang, or take a gigabyte, so it isn't the kernel worker |
| Loads on nodes, the deck's bytes, reading the results, stresses, averages, reactions, every judgement | Core | Pure functions, tested with no solver |
| Running `ccx` | `silico-simulation-worker`, a binary of a new crate, `silico-simulation`, which links nothing | Bytes in, bytes out |
| `ccx` | a program of its own, beside the workers | CalculiX 2.24 built from source with SPOOLES, on one thread, by the recipe |

**`ccx` is a separate program** for three reasons: it ends its process in some 1,200 places, its results are files, and most of its sources grant the GPL's version 2 with no later one, which can't be linked with Silico's AGPL-3.0-or-later (the solver study, 1; a reading, not legal advice). It ships with its source, or an offer of it, and without `cubtri.f`, whose terms are non-commercial.

**4.1 `Op::Mesh`.**

- **In:** the bodies' shapes as the BinTools bytes the core holds, never STEP, which changed the faces of 14 of NIST's 29 parts; and four numbers: `size`, `least`, `per_turn`, `growth`. The worker has no defaults, so the request is all a mesh depends on.
- **Out:** the nodes as doubles; the ten-node elements in `ccx`'s order (the port note, 2.2); each boundary facet's six nodes, body number, and face number; and each three-node piece of a body's edge with that edge's number (**W12**). A mesher that fails gives its own words and the faces it names, by number.
- **The core checks every mesh** before anything reads it: every node finite and in an element; each edge's midnode one and the same in every element that has the edge, which proves the order; every facet the face of exactly one element; every other element face shared by two; every edge piece on facets of the faces that edge joins; and no face of the body without a facet.
- **No search by distance, anywhere.** A node is on a face because a facet says so. A whole table of FreeCAD's fixes is the cost of the search (the port note, 6.2).

**4.2 `Op::Solve`.**

- **In:** the deck's bytes; the private directory; where `ccx` is; which files to send back; and the most memory `ccx` may hold, in bytes.
- **Out:** how `ccx` ended, a code or a signal; what it printed, whole; each file, whole or absent; and the directory's free space.
- **The core makes the directory,** the user's alone, and removes it whatever happened: a worker that's killed can't.
- **The environment** is cleared, then `OMP_NUM_THREADS`, `CCX_NPROC_EQUATION_SOLVER`, `CCX_NPROC_STIFFNESS`, `CCX_NPROC_RESULTS`, and `OPENBLAS_NUM_THREADS` are each 1.
- **Killing.** `ccx` outlives a parent killed by its process ID, which is how `worker.rs` kills today. So the core starts this worker in a process group of its own and kills the group, which took `ccx` with it in 4 to 26 ms (measured). The worker also kills `ccx` when its socket closes, for when the app itself dies.
- **Memory.** The worker samples what `ccx` holds every 250 ms, **compressed and swapped pages counted:** the physical footprint on macOS, and the resident and swapped memory together on Linux. Resident memory alone stops growing once a process swaps. Past the bound it kills the group and reports the figure and the time. The number was the core's, so the worker decides nothing.

**4.3 All of them or none.** `silico serve`, `silico study`, and the app start only with all six workers and `ccx` beside them, naming each one missing and where it looked, as they do with four today: an installation without one is broken.

**4.4 Requests are bytes that fit a frame** (512 MiB). By arithmetic, a deck at the cap of 1,000,000 nodes is about 125 MB and its results about 92 MB. A test proves it with a made mesh and no solver (**W8**).

## 5. The mesh

**Elements are ten-node tetrahedra (C3D10), midnodes on the curved surface, and nothing else is offered.** A four-node tetrahedron is 21 to 65% too stiff and looks right (measured).

**5.1 Sizes.** Constants, each a number in the request, in the mesh's key, and in every read:

| | Value now | |
|---|---|---|
| `size` | the document's | the greatest element, mm |
| `least` | `size` ÷ 5 (**W2**) | without one, Netgen makes 813,000 nodes of a NIST part by following every small fillet |
| `per_turn` | 12 (**W2**) | elements round a full turn of a curve |
| `growth` | 0.3 (**W2**) | how much larger an element may be for each mm away from a small one, in mm |

**Choose them as if they were format.** Once documents hold `mesh.size` alone, these are what those documents mean.

**5.2 Folded elements are straightened, and said.** A second-order element can fold where a curve is tight: 5 of Netgen's 22 meshes at its defaults had one to four. `ccx` can solve such a mesh and answer five times the movement, in perfect balance (measured), so it must never arrive.

1. An element is bad if its Jacobian's determinant isn't above 0 at any of fourteen points: its ten nodes, and the four `ccx` integrates at.
2. A pass finds every bad element, then sets all six midnodes of each to the middle of their edges. Finding first and moving after keeps the elements' order out of it.
3. Passes repeat until one finds none. An element still bad with six straight edges is inverted, and the mesh fails, naming the faces it touches.

The user wrote a size, not a mesh, so this fixes up no value of theirs. **It's always in the read:** how many elements, on which faces, and the farthest any node moved.

**5.3 Two bounds,** each a key of `version`'s limits: `study_nodes`, 1,000,000 nodes counted and never estimated, and `mesh_seconds`, 900 (**W8**). The mesher meets a surface that already has more nodes by itself and stops there. The time limit is also what ends Netgen's hang on NIST's FTC 07.

**The mesher is Netgen 6.2.2602, provisionally** (**W1**). It meshed 22 of 24 test shapes to Gmsh's 18, and under the recipe gave the same bytes on Linux and macOS (run 51653635016). Nothing in this section is Netgen's own, so Gmsh could take its place.

## 6. The deck

The core writes it whole, from numbers alone: its writer's argument holds no text, so no name, ID, note, or path can reach `ccx`, whose `*INCLUDE` reads any file. The bracket's, in outline, with the mesher's nodes made up:

```
** Units: mm, N, MPa, t, s
*NODE, NSET=Nall
1,0,0,0
…
*ELEMENT, TYPE=C3D10, ELSET=E1
1,12,45,7,3,310,311,312,313,314,315
…
** Fixture 1: fixed
*NSET, NSET=H1
3,7,…
** Load 1: force
*NSET, NSET=L1
12,45,…
*MATERIAL, NAME=M1
*ELASTIC
70000,0.3
*SOLID SECTION, ELSET=E1, MATERIAL=M1
*BOUNDARY
3,1,3
…
*STEP
*STATIC, SOLVER=SPOOLES
*CLOAD
310,3,-0.8333333333333334
…
*NODE OUTPUT, DOUBLE
U
*END STEP
```

- **Nodes and elements** in the mesh's order, from 1. `*BOUNDARY` and `*CLOAD` sorted by node, then component. A component that's exactly 0 isn't written; there's no threshold.
- **Set names are fixed words.** `E1` and `M1` are body 1's, so a second body will add lines and move none. `H<n>` and `L<n>` are the study's *n*-th fixture and load in the document's order; gravity, which is on every node, has no set. They're declared for whoever opens the deck and used by nothing, since a node on two fixtures has one row (**W11**).
- **A roller at a slant** is written in the global axes: a node's held directions as rows, reduced on their greatest coefficient. A row with one component left is `*BOUNDARY`. Any other is an `*EQUATION`, its first term that greatest one, as the manual asks. `*TRANSFORM`, FreeCAD's way, would also turn the axes the node's loads are read in (its manual page: "to be used for defining SPC's, MPC's and nodal forces") (**W10**).
- **A static deck holds no density,** since gravity is nodal forces. A frequency deck has `*DENSITY`, the document's decimal with its exponent moved by 12: 2,700 kg/m³ is `2.7e-9`.
- **Numbers.** `ccx` reads 20 characters and drops the rest without a word: `1.234567890123456e-05`, 21 characters, was read as 1.23 (measured). So each double is written as the shortest decimal that reads back as it. Where that's over 20 characters, plain or with an exponent, it's rounded to the most digits that fit, **and the core takes the double that text reads as,** so the two never differ. The narrowest case is FreeCAD's, `-1.234567890123e-102`, exactly 20 (**W10**). The modulus, Poisson's ratio, and the density are the document's own decimals, not doubles.
- ASCII, `\n`, a last newline, and `*END STEP`: a deck cut short exits 0 with no results. No time and no version, where FreeCAD's holds the time.

**A user can read it.** `export` with `format` `inp` writes the deck byte for byte, and its answer says which set is which fixture or load (section 12). The deck's form is no contract.

## 7. The solve, read and judged

**7.1 `ccx` is asked for the movements alone,** `U` at every node, by `*NODE OUTPUT, DOUBLE`, which gave its own doubles bit for bit (measured, run 51660875699). **The core works out the stresses** from them. Three things follow:

- The check below then proves that `ccx` solved the system the core meant: its nodes, their order, its material, its loads. Read from `ccx`, the stresses and the movements would be two files nothing ties together.
- Integration-point stresses come only as seven digits of text, or in a restart file whose layout is private to one version. Neither is read.
- `RF`, the nodal forces, isn't read either, so a roller at a slant needs nothing from `ccx`.

It asks less of a worker and decides more in the core, so invariant 2 holds. The solve itself stays `ccx`'s: the core assembles no matrix and solves none. **The arithmetic is written from the formulas here, never from `ccx`'s Fortran,** which would join GPL code to Silico's.

**7.2 What the file must be:** `ccx` exited 0 and said it finished; it printed no `*ERROR` and **no `*WARNING`,** since none of the solver study's linear or modal decks gave one (run 51666150508); the end mark is there, which a full disk leaves out with exit 0; the node block is the core's own, bit for bit; every node has its movement once; and every value is finite.

**7.3 The arithmetic,** in one fixed order, with no `mul_add` and no `powi`:

- The four points of a C3D10, `(a, b, b, b)` and its three other orders, with a = (5 + 3√5) ÷ 20 and b = (5 − √5) ÷ 20, each of weight 1/24. They're the points `ccx` 2.24 integrates its stiffness at (read in `gauss.f`, where they have 15 digits).
- The strain is the symmetric part of the movement's gradient; the stress is λ tr(ε) I + 2μ ε, λ = Eν ÷ ((1 + ν)(1 − 2ν)), μ = E ÷ (2(1 + ν)).
- A node's internal force is ∫Bᵀσ dV over its elements.
- **To the nodes:** in each element, the one linear field through its four points. At a corner that's A × its own point's stress + B × the other three's sum, A = (1 + 3√5) ÷ 4 and B = (1 − √5) ÷ 4, or 1.9270509831248424 and −0.30901699437494745, which are `ccx`'s constants unrounded; at a midnode, the mean of its two corners.
- **Averaged** at each node, midnodes too, as the plain mean over the elements that have it: `ccx`'s rule, and so FreeCAD's (the port note, 4.4). The von Mises stress is of the averaged tensor. Each node also keeps the least and the greatest of its elements' own, so what an average hides is in the read.

**7.4 A solve counts only if it balances.** At every component nothing holds, the internal force must equal the load the core put there. With S the sum over the nodes of the length of each one's load, and L the diagonal of the mesh's box, each of these is at most the limit:

- the greatest free residual, any component, over S;
- the leftover force's length over S, and the leftover moment's, about the box's centre, over S × L;
- along each held direction, the movement there over the greatest movement of any node.

**The limit is a power of ten** at least 100 times the worst miss of any sound solve in the tests, on both platforms, and at most a hundredth of the least miss of an unsound one, 10⁻³ in the solver study (**W5**). S isn't the loads' vector sum, which is 0 for a pressure in a closed hole.

**What a balance can't see:** a stress of the wrong sign, or two shears swapped, or a point taken for another, since each is wrong in the same way twice. Three tests with hand values hold those (section 16).

**If the first golden case doesn't balance to rounding,** the stresses come from `*EL PRINT`'s seven digits instead, reads show five, and nothing downstream changes (**W9**).

**7.5 Reactions.** A held node's reaction is its internal force less the load there, along the directions it's held in. A node on several fixtures is shared: equally between the `fixed` ones that hold it; else its reaction is written along its rollers' normals (the smallest such sum, by least squares, where there are more normals than directions), each part shared equally by the rollers with that normal.

**Every moment is about one point,** given as `about`: the origin, unless the read asks for another. So the rows add, and the last, `unbalanced`, is what's left. FreeCAD shows no reactions.

**7.6 Time and memory.** `solve_seconds`, 3,600, for every solve; and `solve_memory_bytes`, **half this machine's memory** (**W8**). There's no estimate. The solver study would work one out from the matrix, but the core would order the matrix by its own rule and `ccx` by another, so it would refuse solves that would have run. Nor is there a lower cap in nodes: 100,000 nodes took 30 s and 1.8 GB as a plate and 289 s and 4.5 GB as a block, so a cap that suits a block refuses NIST's own parts at the size Silico chose. The bound is needed beside the system's own: macOS doesn't refuse, it swaps until the time runs out. The app and a `silico serve` that solve at once each have their own bound, so together they can hold the whole machine.

## 8. What a result says

- **The highest von Mises stress** and the greatest movement, each with its place: the point, the face, and the edge where it's on one. Beside the stress, the least and greatest of the elements that meet there.
- **The least safety factor,** yield over von Mises, and what it's measured against. It's worked out at the read from the document's yield strength as it is then, never kept. Without one it's null, with `safety_factor_problem`, as `mass` is without a density. No verdict and no target (U12), and never a default strength.
- **The reactions beside the loads** they balance.
- **At `points`:** each place asked for is answered at the nearest point of the skin, by the facets cut into their four flat triangles, the lowest facet where two tie, with its distance, its face, and the values the facet's own shape functions give there. A place far from the body is answered too, and its distance says so.
- **Six significant digits,** rounded once. What's said of a number is true of it as shown: the factor is the yield strength over the stress *as shown*, past yield is said where the least factor *as shown* is under 1, and of two nodes equal as shown the lowest-numbered is the place. That's the joint design's rule (4.5).

**Four warnings doubt a number.** They're listed with the result, never by `check`:

| Code | When | `elements` |
|---|---|---|
| `stress_at_corner` | The node of the highest stress is of an element with a node on a **sharp inner edge**: its two faces' outward normals turn toward each other by more than 1° there | the edge |
| `stress_at_fixture` | It's of an element with a node on an edge where the faces held by `fixed` fixtures end | the fixed faces there |
| `stress_past_yield` | The least factor as shown is under 1 | the faces with a node past yield |
| `movement_large` | The greatest movement is over a tenth of the longest side of the body's box, where the automatic drawing scale would fall under 1. It's a floor: a thin plate is past linear theory when it moves by its own thickness | none |

- The two normals are the kernel's, at the point, by one new request, `Op::EdgeSides`: an edge and a point, answered with each face's outward normal there and the way into each face. A curved facet's own normal is off by about as much as 1°.
- A roller's edge isn't warned of. On a plane of symmetry the peak there is right.
- **`mesh_coarse` waits** (**W13**). The spread between elements is in every read, but no constant is known that leaves good meshes alone, and a warning's code can't be taken back.

## 9. Natural frequencies

- **What stops it:** what stops a static study, but for loads and fixtures: a missing density does, a free motion doesn't.
- **The free motions come from section 2.4, not from `ccx`,** listed as `rigid` in the same words, each at 0 Hz by what it is. `modes` counts what's above. So `modes: 8` is eight natural frequencies however the part is held, and a free part's first bending mode is mode 1 here and mode 7 in SolidWorks and Fusion, which docs/mcp.md says.
- `ccx` is asked for `modes` + r, r the count of free motions: 0, 1, 3, or 6. In rising order its eigenvalues must be exactly that many and finite; every one past the r-th above 0; and, where r isn't 0, |λᵣ| at most τ² × λᵣ₊₁, τ = 0.001 (**W7**). Otherwise there's no result. The solver study's free plate gave 10⁻⁵ Hz against 45.9, and FreeCAD's free cube turns at 0.0194 Hz, so no fixed frequency would do for the test.
- **The eigenvalues are read from `ccx`'s own table,** to its seven digits and with their sign; the frequency printed beside a negative one is 0 (read in `writeev.f`). The shapes come in doubles, as `U` does (**W14**).
- **A shape has no size and no sign worth reading.** It's scaled so the largest movement is 1. At that node the greatest component is positive; ties, within a millionth, go to the lowest node and then to x before y before z. No stress is worked out.
- **`near`** lists the modes within 1% of one, since modes that close trade shapes with a small change to the mesh.
- **A second bound:** nodes × (`modes` + r) at most 15,000,000 (`study_mode_nodes`), since each mode is 28 bytes a node and the reply must fit a frame. It's counted before the solve.
- A preloaded study comes later. It isn't measured, and `loads` is refused until then.

## 10. Errors and warnings

**One error code is new, `mesh_failed`:** no valid mesh could be made of a study's body at the sizes asked. It has a remedy of its own, another size, and a script can act on that. The solver gets none (the prototype's `solver_failed`). After the checks before a run, a deck `ccx` refuses is Silico's bug, and every other ending is a shortage, a fault, or a result Silico itself refuses. `invalid_result` widens from the kernel's results to any engine's; its string stays.

`feature` is the study wherever nothing else is said. `{study}` is `y0000001 "Bracket under load"`. Every error carries `cause`, `suggestion`, and `candidates` as the contract has them, `ccx`'s and the mesher's words only ever in `cause`.

**10.1 The gate's.** `invalid_input`, the document refused, from the text alone.

| Refusal | `parameter` | Message; suggestion |
|---|---|---|
| `bodies` not one ID | `studies.<id>.bodies` | `the study has 2 bodies, and a study takes one until connections join them` |
| `loads` in a frequency study; `modes` in a static one | `loads`; `modes` | `a frequency study has no loads, and this one has 2`; `leave loads out: Silico doesn't yet work out how a load changes a frequency`. `a static study has no modes` |
| `modes` out of range | `modes` | `a frequency study takes 1 to 100 modes, and this one asks for 101` |
| An ID used twice in a study | `loads.1.id` | as a sketch's, naming the first |
| A face twice in one list; none | `loads.<id>.faces` | as a fillet's edges |
| A value out of 1.7's range | its path | `loads.00000002.force must be above 0 and at most 1000000000 N, got -500`; `turn it round with reversed` |
| `along` `normal` on a gravity | `loads.<id>.along` | `gravity acts on the whole body, which has no one normal`; `give x, y, z, a flat face, or a plane` |
| A string, a bare number, or a wrong unit | its path | the materials design's section 5 |
| `studies` beside `instances` | `studies` | `an assembly holds no studies yet: make the study in the part's own file` |
| More than a limit | `studies`, `loads` | `the document has 101 studies, more than the 100 it may have` |
| `suppress_feature`, `move_feature` on one | `feature` | `y0000001 is a study, which has no place in the timeline` |

**10.2 The study's, at the rebuild.** In `check` as problems and in `stops`. They block nothing else.

| Finding | Code | `parameter`; `elements` |
|---|---|---|
| A face, a direction's face, or a plane that's gone | `reference_broken`, candidates by M2.8's ranking | `fixtures.<id>.faces.<n>`, `loads.<id>.faces.<n>`, `loads.<id>.along`; none |
| `bodies.0` starts no body: gone, not a solid, built on another feature, or used up by a boolean | `reference_broken`, the start to use as its candidate: `p0000002 is a pocket on the body that starts at p0000001` | `bodies.0`; none |
| A face of another body | `invalid_input` | its path; the face |
| A roller's face that isn't flat: `Roller 1 holds a face along its normal, and {face} is a cylinder, which has no one normal`; `hold flat faces with a roller, or fix this one` | `invalid_input` | the first's path; every such face |
| A `normal` force's face that isn't flat: `Force 1 acts along each face's normal, and {face} is a cylinder, which has no one normal`; `give it a direction (x, y, z, a flat face, or a plane), or use a pressure: 500 N over the face's 314.159265 mm² is 1.591549 MPa` | `invalid_input` | `loads.<id>.along`; every such face |
| `along` a face that isn't flat | `invalid_input` | `loads.<id>.along`; the face |

"Flat" is OCCT's type for the surface, as it is for a sketch on a face; there's no tolerance of Silico's.

**10.3 What a run needs.** In `stops` alone, each `invalid_input`.

| Need | `feature`; `parameter` | Message; suggestion |
|---|---|---|
| A material | the body's start; `material` | `p0000001 has no material, which a study needs`; `add one with add_material, then set it on the part or on this body with set_field` |
| `elastic_modulus`, `poisson_ratio`; `density`, with gravity or for frequencies | the body's start; `materials.<id>.<key>` | `p0000001's material a6082t05, "EN AW-6082-T6", has no density, which gravity needs`; `set it with set_field, from the material's data sheet` |
| Every motion held (static) | the study; `fixtures` | `{study}: p0000001 slides along Y and along Z, and turns about X`; `fix a face, or hold it by rollers on three faces whose normals aren't in one plane`. The motions are `free_motions` |
| A load that acts (static) | the study; `loads` | `{study} has no load, so there is nothing to solve`; `add a force, a pressure, or gravity` |

The body that didn't build is `stops`' own row too: the first failed feature's error, as it stands.

**10.4 A run's.**

| Case | Code | `parameter`; `elements` | Held? |
|---|---|---|---|
| The mesher refuses the shape; an element that can't be mended; a mesh that fails 4.1's checks | `mesh_failed` | `mesh.size`; the faces, where they're known | yes |
| More than `study_nodes`, or `study_mode_nodes` | `invalid_input`, both counts and a size that fits | `mesh.size`, or `modes` | yes |
| `ccx` past its memory: `{study}: the solve was stopped at 8.00 GB, half this machine's memory, after 212 s; 120,608 nodes and 75,906 elements need more`; `set a larger mesh.size: fewer nodes need less memory, and a solid block needs several times what a thin part does at the same count` | `resource_exhausted` | `mesh.size` | no |
| `ccx`'s own exits for memory, 16 or 255 with `ALLOCATE failure`, or a kill nobody sent | `resource_exhausted` | `mesh.size` | no |
| Past `mesh_seconds` or `solve_seconds` | `worker_timeout` | null | no |
| The mesher, the worker, or `ccx` crashed | `worker_crashed` | null | no |
| `ccx` printed `*ERROR` or `*WARNING` on a deck Silico wrote | `internal`, its line the cause | null | yes |
| A singular matrix (255, and `spooles.out`); a file cut short; a value not finite; section 7.4's or 9's checks missed | `invalid_result`, each check's figure and limit in the cause: `the body may be held too weakly, or the mesh too poor there: fix a face, or run with a finer mesh; if it stays, report it with the deck` | `fixtures` | yes |
| Stopped by `cancel`, a newer run, the study's removal, or `close` | `cancelled` | null | no |

*Held* says whether the session answers the same inputs again with the same error, as recompute does for a step's failure. A fault of the machine's isn't held: asked again, it runs again. The `internal` rows aren't expected ever to be seen.

**10.5 Warnings.** Five codes, appended to `warning-codes.txt`: `load_on_held_face` (`parameter` `loads.<id>.faces`, `elements` the held ones), and section 8's four, `stress_at_fixture` with `parameter` `fixtures.<id>` and the others with null. Their suggestions:

- `stress_at_corner`: `fillet it, or read the stress away from it: at a sharp inner edge the stress keeps rising as the mesh is refined`
- `stress_at_fixture`: `a fixed face is stiffer than any real support, and the stress along its edge keeps rising as the mesh is refined: read it a little away`
- `stress_past_yield`: `a linear study's numbers don't hold past the yield strength: the real stress is lower and the movement larger`
- `movement_large`: `a linear study assumes movement small beside the part: check the load and its unit`
- `load_on_held_face`: `the load does nothing where the face is held: list faces that can move, or take the face out of the fixture`

## 11. Runs, and the results they leave

**11.1 A run belongs to its session, never to a call.** `run_study` starts one or joins the one going, and waits up to `wait_seconds`, from 0 to 600 (**W15**). A client that gives up on a call at 60 s asks again and gets the same run.

- It waits in the session's queue for the current revision's rebuild, as `check` does. Then it works out the run's key. A kept result under that key is answered with nothing run. A run of that key going is joined. A run of the same study with other inputs is stopped, and this one takes its place. From there it goes on beside the session, off its thread, so the UI never waits (invariant 4).
- **Stages:** `queued`, `rebuilding`, `meshing`, `solving`, `reading`. One run at a time in a process is past `rebuilding`. There's no percentage: 62 of the 64 seconds of a 50,000-node cube are one silent factorization. Each stage has its own clock.
- **`solve: false` stops at the mesh,** checked and kept. It needs the body and `mesh` alone, so a study with no load can be meshed, and its node count is the one thing known of a solve's cost beforehand. A later ask with `true` carries on from it. One with `false` never cuts a solve short.
- **What stops a run:** `cancel` with the study; a newer run of the same study; its study leaving the document by any way; the session's `close`. **An edit doesn't,** nor does MCP's cancellation of the call, which only ends the wait. A finished mesh is kept.
- `status` gains `runs`, `[]` for none:

  ```json
  {"study": "y0000001", "revision": 12, "solve": true, "stage": "solving", "elapsed_ms": 48211, "stage_ms": 31020, "nodes": 12624, "elements": 6707}
  ```

  The core's waker tells a client at each stage and at the end. An MCP call with a progress token gets a notification at each stage. `read_logs` by the study's ID gives the mesher's and `ccx`'s own lines, at `debug`.

**11.2 The key.** A result is **current** when its key is the one the document would give now. It holds the body's rebuild key, the kernel's identity, and the platform; the study's type, `modes`, each fixture's and load's ID and evaluated numbers, and the faces they reach by number; the modulus, Poisson's ratio, and the density where it's used; the four sizes; the mesher's, the worker's, and `ccx`'s identities, their programs' own bytes hashed; and the versions of the core's mending, deck, stress, and entry rules. **It doesn't hold** a name, a note, the study's ID, the material's ID, or the yield strength. A mesh has a key of its own, with no fixture, load, or material in it, so changing a load meshes nothing.

A new `ccx` or mesh worker therefore leaves every result outdated, with its numbers still shown: a result marked current has to be the one a run now would give.

**11.3 Where they're kept.** In `.silico-cache/studies/`, **never committed** (invariant 6), sealed with the user's secret as a step's result is, under a bound of their own of 2 GiB, so a rebuild's cheap entries can't push out a result that took minutes. The least recently used goes first, but a study's latest goes last.

- An entry holds all a read needs: the skin, the values on it, every node's force, and the document's text as it was run.
- A study's latest result is found by the document's file name and the study's ID, so an outdated one is still there when the file is opened again. A renamed file loses only those.
- An untitled document's are in memory until its first save. `cache_clear` removes none: they aren't the rebuild's.
- On another machine, or once the cache is deleted, a study reads as never run: `none`. Nothing in the file says otherwise.

**11.4 Outdated.** An old result stays, apart, and says why (U5). In the `study` read `result` holds a current result or null; an old one is under `outdated`, beside what changed. A client that knows only `result` can't read a stale number as good.

`changed` is `diff`'s answer between the text as run and the text now, in `diff`'s own shape (`parameters`, `materials`, `changes`), less what can't have moved the key: names, notes, other studies, a feature outside the body's chain or one whose own result is the same, and an expression respelt to the same value. `builds` lists which of `kernel`, `mesher`, `solver`, and `silico` changed. If the keys agree the result is current, whatever the texts say, so an undo makes it current with nothing run.

## 12. Commands and tools

Each is a command of the core first, then MCP's tool, the CLI's, and the app's (invariant 3).

**12.1 `study`** reads one, from the current model or the published, asking no worker. For the example, after a run. The loads, areas, and reactions are by hand; the stress, the movement, and the mesh's counts are made up:

```json
{
  "id": "y0000001", "type": "static", "name": "Bracket under load",
  "body": {"start": "p0000001", "feature": "f0000001", "material": "a6082t05", "material_from": "part"},
  "fixtures": [
    {"id": "00000001", "type": "fixed", "name": "Fixed 1", "faces": [{"face": "p0000001.pad.Face(G s0000001.sketch.Edge.e0000006)", "area": 1952.483411}]}
  ],
  "loads": [
    {"id": "00000002", "type": "force", "name": "Force 1", "faces": [{"face": "p0000001.pad.Face(G s0000001.sketch.Edge.e0000003)", "area": 1952.483411, "force": [0, 0, -500]}], "resultant": [0, 0, -500]}
  ],
  "resultant": [0, 0, -500],
  "stops": [], "stops_total": 0,
  "warnings": [], "warnings_total": 0,
  "free_motions": [],
  "mesh": {"size": 2.747466, "least": 0.549493, "per_turn": 12, "growth": 0.3, "nodes": 21044, "elements": 12870, "straightened": {"elements": 0, "farthest": 0, "faces": [], "faces_total": 0}},
  "run": null,
  "failure": null,
  "result_state": "current",
  "result": {
    "revision": 12,
    "stress": {"highest": 88.1042, "at": [10.2, 20.1, 5.01], "face": "f0000001.fillet.Face(G …)", "edge": null, "lowest_element": 86.9, "highest_element": 89.6},
    "movement": {"highest": 0.319204, "at": [60, 40, 0], "face": "p0000001.pad.Face(…)", "edge": "…", "vector": [0.011, 0.0004, -0.319]},
    "safety_factor": {"least": 2.95106, "limit": 260, "limit_from": "yield_strength", "stress": "von_mises", "at": [10.2, 20.1, 5.01], "face": "f0000001.fillet.Face(G …)", "edge": null},
    "safety_factor_problem": null,
    "reactions": {
      "about": [0, 0, 0],
      "rows": [
        {"load": "00000002", "force": [0, 0, -500], "moment": [-10, 17.4392, 0]},
        {"fixture": "00000001", "force": [0, 0, 500], "moment": [10, -17.4392, 0]}
      ],
      "unbalanced": {"force": [0, 0, 0], "moment": [0, 0, 0]}
    },
    "points": [],
    "warnings": [], "warnings_total": 0
  },
  "outdated": null
}
```

- **`mesh`** has its four sizes as soon as the body is built, and its counts once a mesh of these inputs is kept, null until then. `run_study` gives the same object.
- **A load's `resultant`** is exact before any run, but for a pressure on a curved face: that needs the mesh, so it's null until a result has it. `total` on faces that aren't parallel shows its shares adding to `force` and their vector sum less.
- **Moments are in N·m,** as the document writes a torque.
- `failure` is the last run's errors while the inputs are still the ones that failed.
- **A frequency study** has no `loads`, `stress`, `safety_factor`, or `reactions`. Its `result` has `rigid`, as `free_motions`, and `modes`: `[{"mode": 1, "frequency": 1288.95, "near": []}]`.
- **`study: null`** lists each study's ID, name, `type`, `stops_total`, `warnings_total`, `run`, `result_state`, and highest stress, a result's or an outdated one's kept apart in the same way.

**12.2 `run_study`:** `{"session": "s1", "study": "y0000001", "solve": true, "wait_seconds": 45}`.

```json
{"study": "y0000001", "revision": 12, "state": "running", "how": "started", "run": {"stage": "solving", "elapsed_ms": 45003, "stage_ms": 30110, "nodes": 21044, "elements": 12870}, "mesh": {}, "result": null}
```

`state` is `running` or `done`; `how` is `started`, `joined`, or `kept`; `mesh` and `result` are the read's own objects (`{}` stands for one here), by the same code. `result` is null with `solve: false`. A study that can't run, a run that failed, and one that was stopped are refusals, by section 10.

**12.3 The edits.** `add_study` adds one whole, as the document writes it, and `study_add` adds fixtures and loads into one, by one rule of names: `add_<thing>` makes, `<thing>_add` adds into. IDs, names, `mesh`, `modes`, and an `acceleration` are filled where left out, and the reply says which. A copy is a read and an add with the study's own ID left out. **Both answer `read`,** the study as `study` reads it at the edit's revision, so an agent sees at once that the part can still slide. That waits for the model, as `add_feature` does for a face sketch's `default_x`, and neither is refused for what the read finds.

**12.4 Views.** `study_shape` gives the skin's triangles, each run a named face, with the movement and one value at each node, packed as `meshes` packs, with `held`. `render` gains `study`: the body coloured by one result and bent by a scale, automatic at a tenth of the body's longest side. Both put `result_state` first, and an outdated picture is drawn dimmed, never in full colour.

**12.5 `export`** gains `format` `inp`: `features` the study's one ID, `tolerance` null. It writes the deck a run of the current revision would solve, never starts a mesh, and refuses a study with none: `y0000001 has no mesh of its present inputs to write a deck from`; `run_study with solve false makes one`. Its answer gains `deck`, null for the other formats:

```json
"deck": {"study": "y0000001", "nodes": 21044, "elements": 12870, "sets": [{"set": "H1", "fixture": "00000001", "nodes": 412}, {"set": "L1", "load": "00000002", "nodes": 233}]}
```

**12.6 The reads there are.** `outline` lists the studies after the joints, each fixture and load on a line, an expression beside its value and `automatic (2.747466)`. `diff` lists a study's changes in `changes`, by its ID and `set_field`'s path. `check` lists a study's problems and never runs one. `text`, `undo`, and `redo` carry the block. The undo steps are *Add study Bracket under load*, *Set Force 1's force*, *Remove study Bracket under load*. `timeline` lists no study.

`cancel` gains `study`, required with `run_study` and refused with anything else. It may be left out of a request, which then means what it meant (docs/design/m4.1-command-api.md, section 8). It answers `{"command": "run_study", "study": "y0000001", "stopped": true}`.

**`version`'s limits** gain `studies`, `study_members`, `study_faces`, `study_modes`, `study_mode_nodes`, `study_nodes`, `study_points`, `study_result_bytes`, `mesh_seconds`, `solve_seconds`, `solve_memory_bytes`, and `wait_seconds`. `solve_memory_bytes` is the one value of `version`'s that differs between machines, and its description says so.

**12.7 The tools' bytes,** name, description, and input schema, as the tool ruling counts them, from drafts of each, out of 20,000:

| Tool | Bytes | Its description's characters, of 1,024 |
|---|---|---|
| `add_study` | 2,051 | 797 |
| `study_add` | 3,640 | 754 |
| `study` | 2,306 | 814 |
| `run_study` | 1,468 | 648 |
| `study_shape` | 1,749 | 485 |
| `render`'s `study` | 581 | |
| `cancel`'s `study`, and words in `cancel`, `export`, `set_field`, `remove_feature`, and `read_logs` | 524 | |
| **In all** | **12,319** | |

- **What's left,** some 7,700, is for frequencies (`modes`, `study_add`'s refusal, a `mode` in `study` and `study_shape`), then connections.
- **`add_study`'s `fixtures` and `loads` are loose:** its schema says "as `study_add` takes them", and the gate checks them. Typed twice, they'd cost some 2,000 bytes more. That bends the ruling's "each input schema complete", as `add_bolted_joint` does, so it's marked for veto with it.
- **`render`** is held at its own bytes by the ruling, so it asks for these by name.
- **In the server's `instructions`** (193 characters): "To find a body's stress under load, add_study with its fixtures and loads, then run_study, asked again while it answers running; study gives the numbers and says when an edit has outdated them."
- **Not before** M7.5's tools and the first trim have merged: with M7.5's open pull requests the list is 11 bytes under its ceiling.

**12.8 The CLI.** `silico study [--study=ID] [--json] FILE...` runs each study, or the one named, and prints its numbers. A kept current result is printed as `kept`, with nothing run. Exit 0: every study gave a result, warnings or not, since Silico gives no verdict. Exit 1: a study can't run, or failed for the document's reasons. Exit 2: it couldn't be run (usage, a missing worker, a crash, a time limit, memory). `--json` gives a line a study. A file with no studies is exit 0, saying so on stderr.

## 13. Where this differs from FreeCAD 1.1.3

The behaviour ported is the port note's. Each difference has its reason there or above.

| | FreeCAD | Silico | |
|---|---|---|---|
| A force on a curved face | short by its mesh's area over the true one | its share exactly | 2.1 |
| A force's direction | the first face's normal, if none is given | always given; `normal` only on flat faces, each its own | question 9 |
| Faces to nodes | by distance; one that finds none is written empty | by the mesher's numbers; a face with no facet fails the mesh | 6.2 |
| Loads a frequency study can't use | dropped without a word | refused | 1.6 |
| A body that can move | solved | refused, each motion named | question 13 |
| No load | allowed | refused | question 14 |
| Fixtures and loads on edges and points | allowed | faces only | question 12 |
| Elements | first or second order | second order | question 6 |
| Stresses at the nodes | `ccx`'s, by constants of five decimals: 100 MPa reads 99.999 | the same rule, unrounded | 7.3 |
| Reactions, a balance, an outdated result | none | always | question 18 |
| The deck | has the time, and labels as comments | neither | 6 |

## 14. Room for connections

Contacts and bolted joints come with their own designs. This says what the first release must not shut out.

- **`connections`,** between `loads` and `mesh`, is a later key and so a format version. It isn't written empty now, since a study with connections means something an older Silico can't work out.
- **A study will name the joints it reads, never by default:** a joint in place of `faces` in a later kind of fixture (the joint design's level 1), or an entry of `connections` (levels 2 and 4). Read by default, a new joint would change an old study's answer. So no code may assume that every fixture has `faces`.
- **A joint's reactions never reach `check`.** Results aren't on every machine, and `check` answers the same on each. A read will say which result they're from, and whether it's outdated.
- **The kept result has every node's force,** so a reaction by hole can be read later with nothing run again.
- **A facet belongs to a face of the shape that was meshed,** which is the body today. A ring round a screw will be a part of a face, so no read may assume that a named face is the least a facet can belong to.
- **A `body` in a result is always a feature's ID.** A screw, which is no body, will get a key beside it.
- **`static` doesn't mean linear,** or one solve. Contact is neither.
- **The stress's source belongs to the study's kind.** Section 7.1 holds while the material is linear and strains are small. Plasticity needs `ccx`'s own stresses, and a contact face's nodes balance in pairs. The key holds the rule's version, so either can come.
- **In an assembly** an element needs an instance beside it, and these are bare strings. A study there will need a new `v` of the type.

## 15. Determinism

**The mesh:** the same bytes on Linux x86 and macOS ARM under the recipe, for each of the 9 or 10 shapes compared (run 51653635016). **The solver:** built from source under the recipe, the same bits run after run on Linux, on one thread (run 51648042036). **Not measured: that build on Linux against macOS** (**W4**). conda-forge's package differs between the two by up to 1.3 × 10⁻¹¹ of the greatest stress. The recipe has no Fortran compiler today and would gain gfortran 15.3.0, pinned, with `-ffp-contract=off`.

Everything a result holds is the core's own arithmetic on one array from `ccx`. So if `U` is the same to the bit on both, the whole result is.

**For Trevin, once W4 is in:**

- **(a) Both inside invariant 5.** `tests/determinism/study-reference.json` holds the bits of the mesh and of `U`, checked on both platforms, and the invariant's list of references gains its name.
- **(b) The mesh inside, the solve outside,** with a sentence like the render worker's: *a study's solve is outside this: nothing the solver returns goes into a document, a name, a key, or a value compared by bytes.*

**The recommendation is (a) if W4 finds them equal, and (b) if not.** The design obeys (b)'s sentence already: results never enter the document, a key holds the inputs and the programs and never an answer, and expected values are compared within a stated bound. Contact should be under (b) either way: its elements change state on a last bit, which moved a stress by 10⁻⁵ between platforms.

## 16. Tests

Every expected value is from outside the code: a hand calculation, a published benchmark, or FreeCAD. Each case says its **kind,** which says how it's judged:

| Kind | Judged |
|---|---|
| Exact on any mesh | One mesh, to rounding |
| Smooth, with an exact answer | The default size and half of it: the finer within the case's bound, **and its error at most half the coarser's.** One mesh in a loose bound can pass with a load 0.3% out |
| Published, or a theory's | One mesh, within the source's own error |
| Singular | Two sizes: it **rises**, and the warning says so |

**16.1 By hand, through the real workers:**

| Case | Expected | Kind |
|---|---|---|
| A bar 100 × 10 × 10, E 210,000, ν 0.3, its end and two sides that meet on rollers; pulled by 10,000 N, then by 100 MPa | 100 MPa everywhere, +; 0.0476190 mm; each free side in by 0.00142857 mm | exact |
| The same at ν 0 and 8,000 kg/m³, 125,000 m/s² along it | 100 − x MPa; 100 at the held end; 0.0238095 mm; reaction 10,000 N | exact |
| The first, turned 30° about an axis | the same, by rollers at a slant; reaction by statics | exact |
| A stepped block, no two faces alike, fixed on one; each load kind on each other face in turn, then `each` and `total` on two, a pressure beside the held face, and gravity | the reaction's force **and moment about a stated point,** by statics | exact |
| The bar under gravity, ν 0.3 | the reaction is `mass_properties`' mass × the acceleration | exact |
| A cantilever 100 × 10 × 10, 1,000 N, ν 0 | tip 1.91619 mm, bending and shear; 540 MPa one depth from the root | smooth |
| The same, the stress at its held edge | no value: `stress_at_fixture` | singular |
| A thick cylinder, radii 30 and 50, 1 MPa inside, E 210,000, ν 0.3, any length, as a quarter on three rollers, one end free | at the bore: hoop stress 2.125 MPa, von Mises 2.76417, and 3.46429 × 10⁻⁴ mm outward | smooth |
| A stress with three distinct shears, from movements set by hand | each in its own place | exact |
| Bending on two elements, by hand | each corner its own | exact |
| NAFEMS LE10, beneath the document, since its fixtures aren't faces held flat | −5.38 MPa, within 2.5% | published |

For frequencies, a bar 1,000 long with a section 10 × 10, and a short cantilever. Its bending modes would come first (8.33 Hz, 52.2, and on), so rollers on its sides take them away:

| Case, E 210,000 MPa | Expected | Kind |
|---|---|---|
| The bar, 7,900 kg/m³, ν 0, one end and two sides that meet on rollers | 1,288.95, 3,866.85, 6,444.75 Hz: odd multiples of the first | smooth |
| The same, on the two sides alone | one `rigid`, along the bar; 2,577.90, 5,155.80, 7,733.70 Hz | smooth |
| A block nothing holds | six `rigid`, each named, and `modes` above them | a count, exact |
| A cantilever 100 × 10 × 10, 7,850 kg/m³, ν 0.3, fixed | 828.94 Hz, Timoshenko's, within 1%; modes 1 and 2 a pair, each in the other's `near` | theory |

**16.2 FreeCAD as the oracle,** on **Silico's own mesh** given to headless FreeCAD 1.1.3, so the mesh isn't what's compared. FreeCAD puts its own constraints on the same faces and writes its own deck. First the two decks are compared as what they mean: the held nodes and directions as sets; each node's load, FreeCAD's `*DLOAD` rows turned into nodal forces by the harness; the material's numbers. Then the answers, to about 10⁻⁵ of the largest value, which is what FreeCAD's rounded constants allow.

- The harness gives FreeCAD the skin's triangles, without which its force takes an older road that drops elements; uses only meshes with nothing straightened, since FreeCAD finds nodes by distance; and maps each load to the FreeCAD object that means the same, written in the case. Gravity's cases have flat faces, where the mesh's volume is the body's.
- **Listed as differences,** each with both answers and which is right by hand: section 13's first three rows.
- **Never compared,** since FreeCAD has none: reactions, the balance, the free motions, the safety factor, a roller at a slant.
- That headless FreeCAD takes a mesh node by node with its skin is read from its source, not run.

**16.3 With no solver, on every pull request:**

- The format: read, written, gated, edited, undone, removed; each refusal's words.
- The check: each motion left free in turn; three rollers round a corner; two a hair apart.
- The deck: golden decks byte for byte, the first ones worked by hand; numbers at 20 and 21 characters; no name, time, or ID in it.
- Loads on nodes: a force's nodal forces sum to it in force and moment; a flat facet's corners 0 and midnodes a third each; FreeCAD's node orders (`test_mesh.py`).
- The mesh's checks and mending, on elements made by hand.
- The reader: recorded files, then each cut short at every record, a value not finite, a node missing or moved by a bit, a warning, a bad exit.
- Runs, waiting, cancelling, staleness, and every command's envelope, **on a fake mesher and a fake solver that replay the recordings,** as the fake kernel serves the core's tests now. The simulation worker's own tests run a small program of Silico's in place of `ccx`: one that sleeps, one that keeps taking memory, one that leaves its file unfinished, one that ignores a closed pipe.
- A solver that lies: the solver study's decks that finish and are wrong, each an error here.

**16.4 The done test,** as M4.9's bracket: a recorded MCP session that CI runs from its `spec.md`, and a live run by a fresh agent given only `silico serve`.

> Hold the bracket by its back and push 500 N down on its base. Say how hard it's stressed and where, and make it better if a sharp corner is what's wrong.

It starts with the inside corner sharp, and:

1. holds the back by a roller; is told two slides and a turn are free; fixes it instead;
2. runs, and is told by `stress_at_corner`, with the edge's name;
3. fillets that edge by that name; reads the old result as `outdated`, the fillet named as what changed;
4. runs again: no such warning; the reactions equal and opposite to the load, both times, and their moment about a point it names;
5. reads the stress on the base's top at x = 20, y = 20, 40 mm in from the free end and 10 mm from the fillet's toe: **47.7 MPa by hand, within 5%.** (500 N spread over 1,952.483 mm², the holes' area left out, has a moment of 7,951 N·mm there, on a section of 40 × 5: 6M ÷ bt².)

The prototype's 88 MPa at the fillet is no expected value: its rise is a made-up curve.

**16.5 For frequencies,** the same bracket: a study from the static one's fixtures, its first mode read, and a `loads` refused in 10.1's words.

## 17. Protected changes

Listed, and **not made** here. Each lands with its step, approved there.

1. `document-schema.json`: `studies`, and `Acceleration`.
2. `error-codes.txt`: `mesh_failed`. `warning-codes.txt`: the five. `invalid_result`'s description.
3. `commands/`: the new `add_study`, `study_add`, `study`, `run_study`, and `study_shape`, with examples; `status` (`runs`), `cancel`, `version`, `export`, `render`; `remove_feature` and `suppress_feature` (`broken`), `move_feature` (`rewired`'s field), `outline`, `diff`, `check`.
4. `tools.json`: the five tools and the widened words; `crates/silico-cli/tests/contract/study-line.json`, new.
5. `tests/golden/studies.silico`, a document with studies; `tests/golden/simulation/<case>/`, each with its mesh, its deck, and **what `ccx` gave for it,** so a deck can't change without its recording made again; and `cases.json`, with every value by hand, its formula, its kind, **and its bound,** since a bound widened to pass is the cheapest way to go green.
6. `tests/oracle/studies/`, documents and `cases.json`, as `tests/oracle/measures/` is.
7. `tests/determinism/study-reference.json`: bits, or values and their bounds, as invariant 5 is answered.
8. **ARCHITECTURE.md,** the maintainer's to agree: invariants 5, 6, and 7; the mesher and CalculiX in invariant 1's list of what runs only in workers; the two workers in *Process model*; and gfortran in the recipe.

## 18. Waiting on a number

| | What waits | Now | Who, or which step, gives it | If it comes out otherwise |
|---|---|---|---|---|
| **W1** | The mesher | Netgen 6.2.2602, provisionally | the mesher study's full run | Gmsh; the worker's inside, not the design |
| **W2** | `least`, `per_turn`, `growth` | size ÷ 5, 12, 0.3 | the same: 1/5 and 1/20 are being tried | three constants; free until a release |
| **W3** | The automatic size's rule | ∛V ÷ 10, √A ÷ 50 | the same. The mesher study calls it SolidWorks Simulation's; the UX study found only that its size is "based on the model volume and surface area", so until a page is cited it's Silico's own | the two constants, before the first release |
| **W4** | The solver on Linux against macOS | not known | run 51666150753 | invariant 5's (a) or (b); nothing else |
| **W5** | The balance's limit | between 10⁻¹² and 10⁻⁵, by its rule | the step that runs the answers by hand | none if a power of ten fits; if none does, W9's way back |
| **W6** | The holding angle, 10⁻⁶ rad | reasoned, not measured | the same step: a block on two rollers 10⁻³ to 10⁻⁸ rad apart | the constant; it's in no file |
| **W7** | τ, 0.001 | two sound solves | the frequencies' step | the constant |
| **W8** | The caps, the times, and half the memory | no macOS figures | run 51666150753, the mesher's full run, and the frame test | `version`'s values; up is free, down refuses what ran |
| **W9** | That the core's stresses balance `ccx`'s own system to rounding | read in its source, not run | the first golden case | seven-digit stresses from `ccx`; five digits shown |
| **W10** | That `ccx` reads each number form to the double Rust does; that `*EQUATION` holds a slant | read | the solver step's golden cases, on both platforms | another form; another card |
| **W11** | That unused sets draw no warning | FreeCAD's decks have them | the same | the sets become `**` lines |
| **W12** | The mesher's edge numbers against the kernel's | "in their data", unchecked | the mesh worker's step | the edge found from the two faces it joins, the faces named where two edges join them |
| **W13** | `mesh_coarse`'s constant | none | the answers by hand, at several sizes | the code is never added |
| **W14** | A frequency's shapes in doubles | measured for a static step | the frequencies' step | seven digits |
| **W15** | 45 s and 600 s | one figure: some clients give up at 60 s | the live agent's run | words; 600 can go up |

## 19. Decided, and how to undo it

By Fable on 2026-12-24, on the evidence of the four studies, **the maintainer's veto open on each.** The rulings are in the decisions log.

| Choice | Undone by |
|---|---|
| **1.1:** `studies` beside `features`, in ID order | `fmt` before the first release; after it, a format version, as for every FORMAT row |
| **1.2:** `bodies`, a list of one, the body's start | the same |
| **1.3, 1.4:** the words: `fixtures`, `fixed`, `roller`, `share` with `each` and `total`, `along`, `normal`, `reversed`, `automatic` | the same |
| **1.4:** `normal` into the face, while a named face points out | the same, and every stored force with it |
| **1.4:** no edge, no vector; **2.1:** no `normal` on a curved face; **1.3:** no roller on one | allowed later for nothing |
| **1.6:** `frequency`, `modes` above 0 Hz, no `loads` | `modes`' meaning: a new `v`; `loads`: an addition |
| **1.7, 1.9:** a study never stops an edit; the gate reads its text alone | tightening refuses files that are valid now |
| **1.8:** nothing of a result in the document | an addition, but a version after the first release: decide it with invariant 5 |
| **2.4:** no soft springs; the motions named | an option a study states, later |
| **3:** what `check` says and what it doesn't | a warning can be added, not taken back |
| **5.2:** folded elements straightened, and said | one step of a rule |
| **7.1:** the stresses are the core's | W9's way back |
| **7.5:** one point for every moment, and how a shared node is shared; **8:** six digits, compared as shown | free until the read ships |
| **7.6:** no estimate; half the memory | constants |
| **10:** `mesh_failed`, five warnings | never |
| **11.1:** cancelling a call doesn't stop its run | never, once clients rely on it |
| **11.4:** `result` apart from `outdated` | never the other way |
| **12.7:** five tools; `add_study`'s loose lists | free before the first release |
| **12.8:** `silico study` in the first release | its exit codes and line are a contract once scripts use them |

**Settled in writing this,** where two rulings met or neither spoke; each is the author's, to be vetoed with the rest:

1. A `bodies` that starts no body is `reference_broken` with the start as its candidate, not `invalid_input`: one ruling had each.
2. `mesh` in the read has its sizes before a mesh is made, and null counts, so there's one object and not two.
3. The mesh gives its edges' pieces, and the kernel gains `Op::EdgeSides`: `stress_at_corner` needs both, and the ruling on messages had left them out.
4. Gravity's nodal forces are scaled to the body's own mass, as a force's are to its share.
5. A node on more rollers than the directions they span has its reaction shared by least squares.
6. A slant is an `*EQUATION`.
7. The bound on nodes × modes, and its 15,000,000.
8. The eigenvalues are read from `ccx`'s text, seven digits for six shown.
9. The app and `silico serve` need all six workers and `ccx`.
10. `points` are found on the facets' four flat triangles.
11. `growth` is a slope, which is what Netgen's own 0.3 is, not a ratio.

**Hardest to undo:** the codes; the words in the document; `modes`' meaning; and a run that outlives its call. **Fable is least sure of** `share` as a key; `normal` in while a named face points out; the 1° of a sharp corner; and half the machine's memory.

**Left open:** a study's summary in the document (1.8); a study's own material; sizes on named faces; symmetry and hinges as fixtures of their own; a mass or a displacement as a load; the tensile strength as a second criterion for the safety factor, likely the material's key; a live memory figure beside the solve's clock; stopping one of two processes that solve at once; `cache_clear` for studies; and Windows.

## 20. The port note's questions, answered

| | | Here |
|---|---|---|
| 1 | Where a study lives | 1.1, beside `features` |
| 2 | What's saved | 1.8, nothing in the document; 11.3 |
| 3 | Bit-identity | 15, Trevin's, once W4 is in |
| 4 | How `ccx` runs | 4, a worker that starts it |
| 5 | The deck | 6, the core's; read by `export` |
| 6 | Elements | 5, C3D10 alone; folded ones straightened |
| 7 | Faces to facets | 4.1, the mesher's numbers |
| 8 | A force's total | 2.1, exact for each face; `each` or `total` |
| 9 | A force's direction | 1.4, always given |
| 10 | Pressure's sign | 1.4, above 0 with `reversed`, not the note's sign: every other load has the same key |
| 11 | Supports | 1.3, `fixed` and `roller` at any slant |
| 12 | Faces only | 1.2, yes |
| 13 | Too few supports | 2.4 |
| 14 | No load | 3, refused |
| 15 | Which stress | 7.3, the mean, with the elements' own range |
| 16 | Safety factor | 8, yield over von Mises |
| 17 | Modal | 9 |
| 18 | Reactions | 7.4, 7.5 |
| 19 | When a result counts | 7.2, 7.4 |
| 20 | New numbers | the materials design; `Acceleration` here |
| 21 | Materials | the materials design |
| 22 | One body | 1.2 |
