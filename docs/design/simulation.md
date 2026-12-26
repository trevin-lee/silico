# Design: simulation

**Status: a design, for review. It changes the document's format, so every choice marked FORMAT is for the maintainer's veto;** Fable decided them on 2026-12-24 (section 19). Only a static deck and the judgement of its answer (section 6, and 7.1 to 7.4), in the core, and the worker that runs the solver (4.2, all but reading its memory on macOS) are built, and no command reaches them. Nothing here is in the app: the workspace waits for the prototype (#782) the maintainer approves. The steps are in docs/roadmap/simulation.md.

A study says how one body is held and loaded, and answers how far it moves and how hard it's stressed: a linear static stress study first, then its natural frequencies. CalculiX's solver, `ccx`, does the solving, as FreeCAD's module has it do. Contacts and bolted joints come later, and section 14 says where they fit.

**What's Trevin's alone:** two questions, since each decides an invariant of ARCHITECTURE.md, and three smaller changes of its words.

1. **Invariants 6 and 7: a study stands beside the timeline** (section 1.1). Nothing of the format is built before he agrees. The board's report `beside-the-timeline` asks him, for joints and an assembly's instances too, in these words:

   > 6. **Documents are git-native text.** The file stores the feature timeline (in an assembly, its instances instead), any parameters and materials, and what stands beside the timeline: joints and studies. It never stores B-rep, a mesh, or a study's results: those are rebuildable caches and are never committed. No LFS.

   and one sentence at the end of 7:

   > An instance, a joint, or a study isn't a feature: it reads finished bodies, makes and changes none, and no feature reads it.

2. **Invariant 5: whether a study's mesh and its solve must be the same to the bit on every platform** (section 15, which says what each answer costs). The recommendation is yes. **This design holds if the answer is no,** and a yes takes nothing back from it.
3. **Invariants 1, 2, and 8** each gain a few words, his to agree though none is a question of direction:
   - 1: *OCCT, PlaneGCS, the mesher, and OndselSolver run only in worker processes, and CalculiX only as a program a worker starts.*
   - 2: a sentence for these workers, as the render worker has one: *the simulation worker takes a deck and gives back what the solver wrote; the mesh worker takes a shape and sizes and gives a mesh; the core has decided every name, load, and judgement.*
   - 8: `ccx`'s memory has to be read, and this machine's. On macOS neither is in the standard library. A crate GPUI and `silico-view` bring already, `sysinfo`, reads the machine's; none reads what a process holds as macOS counts it. So it's a system call of Silico's own, in the simulation worker's crate, a new dependency, or macOS's own `footprint` program, run for each sample (section 4.2).

**Some numbers here aren't measured.** Each is marked **W** and a number, and section 18 says what it waits for and what it could change. No rule waits on one, only its constant, unless its row says so.

The sources: docs/ports/fem.md (*the port note*, and its question numbers); docs/study/simulation-ux.md (*the UX study*, U1 to U14); the prototype's SIMULATION.md (#782); docs/study/simulation-solver.md (#807, *the solver study*), not merged yet; docs/study/simulation-mesher.md (*the mesher study*); docs/design/quantities-and-materials.md (#794, *the materials design*), which owns forces, stresses, and materials; docs/design/bolted-joints.md (#799, *the joint design*); docs/roadmap/m8-assembly.md (#787); and *the tool ruling*, Fable's of 2026-12-24 on the MCP tool list.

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
      {
        "id": "00000001",
        "type": "fixed",
        "name": "Fixed 1",
        "faces": [
          "p0000001.pad.Face(G s0000001.sketch.Edge.e0000006)"
        ]
      }
    ],
    "loads": [
      {
        "id": "00000002",
        "type": "force",
        "name": "Force 1",
        "faces": [
          "p0000001.pad.Face(G s0000001.sketch.Edge.e0000003)"
        ],
        "force": 500,
        "share": "each",
        "along": "normal",
        "reversed": false
      }
    ],
    "mesh": {
      "size": {"type": "automatic"}
    }
  }
]
```

That's its canonical form: `faces` a name to a line, as a fillet's `edges` and a shell's `faces` are, and so each fixture and load a key to a line. Two branches that change one load, one its force and one its faces, then merge clean. (`edges`, `skip`, and `faces` are the lists the writer lays out so, and it needs no new rule.)

The other kinds, laid out here to be read:

```json
{"id": "00000003", "type": "roller", "name": "Roller 1", "faces": ["…"]}
{"id": "00000004", "type": "pressure", "name": "Pressure 1", "faces": ["…"], "pressure": 2, "reversed": false}
{"id": "00000005", "type": "gravity", "name": "Gravity 1", "acceleration": 9.80665, "along": "z", "reversed": true}
```

**1.1 `studies`, beside `features`.** A study makes no geometry, nothing is built from it, and it reads the finished body, so a place in the timeline would say nothing true.

- It comes last, after `joints`: `silico`, `units`, `naming`, `parameters`, `materials`, `material`, `features`, `joints`, `studies`. It's left out when empty, so every document written today keeps its bytes. `"silico"` stays 1.
- Studies are sorted by ID, as materials and joints are, so two branches that each add one conflict less often. The app lists them by name. The first study on each of two branches always conflicts, and so does a first study beside a feature added at the end, since the block opens on the line that closed `features`.
- **A Silico without this refuses a file that holds `studies`,** naming the key. That's why it's worth adding before the first release.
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

- **`bodies` is a list of one,** so a study written today already has the form a study of two bodies in one part will have. It names the start, not the last feature, because the start stays put while the body is worked on. The `study` read gives both, since `mass_properties` and `elements` name a body by its last; an error names the start.
- **The body's material is the body's.** A study neither stores nor overrides one (U3). An override can come later as a key.
- **A fixture's or a load's ID is unique within the study,** both lists together, as a sketch's points and constraints are. A path is `loads.00000002.force` or `fixtures.00000001.faces.0`, with the study's ID as the `feature`, in errors, `set_field`, and `diff` alike.
- **`name` is required on each,** filled by the adder with the kind and the lowest number not in use: *Fixed 1*, *Roller 1*, *Force 1*, *Pressure 1*, *Gravity 1*.
- **`faces` are stable names,** in the order given, one or more, each once. There are no edges and no points: a force on one has no finite stress under it (question 12).
- **`bodies` and `faces` hold bare strings,** as every stored name in a part does. Objects were weighed for the day an assembly holds a study (section 19).

**1.3 Fixtures.** `fixed` holds each face in all three directions. `roller` holds each face along its own normal and leaves it free to slide in its plane: flat faces only, at any slant. The word is half of SolidWorks' *Roller/Slider*. The other half, `slider`, is a joint of the assembly plan's that lets a part move one way (decision 5), where this lets a face move two. The app's button reads *Roller* too, and its search finds it under *slider* and *frictionless support*.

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
- For a plate 200 × 200 × 1 the second term rules: 5.685068 mm.
- It's written out, never a key left out, since a document says everything it means (D6).
- **No other size is the user's yet.** The least size, the elements a turn, and the growth are constants (section 5), and every read shows them. Sizes on named faces come later.

**1.6 A frequency study** has `type` `frequency`, no `loads`, and `modes`: how many frequencies above 0 Hz to find, a plain whole number from 1 to 100, which the adder fills with 8.

```json
{"id": "y0000002", "type": "frequency", "v": 1, "name": "Bracket's frequencies", "bodies": ["p0000001"], "fixtures": [], "modes": 8, "mesh": {"size": {"type": "automatic"}}}
```

That's laid out to be read, not in canonical form. A load that does nothing would be a document that says something untrue, and it would start to count the day a preloaded study is built. Refused now, it can arrive with one meaning. FreeCAD drops such loads with no word (the port note, 2).

**1.7 What the gate checks, and what the model checks.** **A study never stops an edit of the model.** The gate reads a study's text alone: its forms, ranges, counts, IDs unlike each other, and expressions.

- **Of a name it asks only that it's a string that isn't empty.** It never looks for a face's maker, as it does for a fillet's edge, or it would refuse the very edit that removes one. A string that's no face's name (`"back"`), an edge's name, and an unstable name are each the study's own error at its path (10.2).
- `along` is `normal`, `x`, `y`, or `z`; or a string in an ID's form, a plane's; and any other string is read as a face's name. So `"-z"` is a name that doesn't read, and its error says to use `reversed`.
- Whether a face, a plane, or a body is there is found at the rebuild, as a joint's walls are. One that isn't is the study's own `reference_broken` at its path, with candidates, never re-pointed. The study then can't run, and nothing else is blocked. `check` lists it, as it lists a joint's.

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

Poisson's ratio may be anything the materials design allows, from above −1 to under 0.5: a study takes one below 0 (that design leaves it to this one), and `ccx` does.

**1.8 What isn't in the document:** any result, any fingerprint, a target safety factor, a probe, a colour range, a `suppressed`. A view is the client's, as the camera is.

What that gives up should be plain. A reviewer of a pull request can't see what a study came to without running it, or that a change moved a stress. A stored highest stress, checked as a fingerprint is, would show both. It waits on invariant 5's answer, and it would need invariant 6's words asked about again. After the first release it would also need a format version.

**1.9 What edits do to a study.**

| Edit | The study |
|---|---|
| `remove_feature` or `suppress_feature` on a feature a study names, by a face's maker, a plane, or a body with nothing left | Taken. Each place that named it is broken. The reply gains `broken`, a list of `{"feature": "y0000001", "field": "fixtures.00000001.faces.0"}`, found from the text |
| `remove_feature` or `move_feature` that changes where the body starts | `bodies.0` follows, exactly where a body's `material` does, and is listed in `rewired`, `from` the old start `to` the new. **Putting the start back** takes one step more, as it does for a material (the materials design, 3.3): set `bodies.0` back to `from`, once the feature is added again and before its consumer's `base` is set |
| Any other edit that takes a face | Found at the rebuild |
| Unsuppressing, or undo | Whole again with nothing edited, and a kept result is current again |
| `set_field` with the study's ID | Any path but an `id`, a `type`, a `v`, and `mesh.size.type`, refused as a feature's are. A fixture or a load may be given whole at its path. Null removes it. A member's `id` must be its path's. Where that ID is there already, its `type` must be the one it has; where it isn't, the member is added, so what `before` gave puts one back. (A sketch's members can't be added or removed so; a study's can, since nothing else names one) |
| `remove_feature` with the study's ID | Takes it out and answers with it, as `add_study` takes it back |
| `suppress_feature` or `move_feature` on a study | Refused: it has no place in the timeline |
| `rename_parameter`, `remove_parameter`, `parameters`' `readers`, and the sketch edits that list the names they touch | Read a study's expressions and names as any feature's |

FreeCAD and SolidWorks both let the edit through and leave the load dangling. A joint refuses instead, because its holes are what it is; a study's faces are only where it's applied, and a broken load keeps its value and its other faces.

## 2. What a force and a fixture are

**2.1 A force on faces.**

1. **Each face's share** is known before any mesh: the whole `force` under `each`, or `force` × its area over the areas' sum under `total`, by the kernel's true areas. The read states it.
2. **Each node's weight** is ∫N dA over the face's facets as they are, curved, by one fixed six-point rule of degree 4. On a flat facet with three straight sides that's 0 at each corner and a third of the facet's area at each midnode, to rounding (the port note, 3.4). It isn't on one with a curved side, as beside a hole in a flat face, and no case is made of either: the rule is the same for every facet.
3. **Each node's force** is the share × its weight over the weights' sum, along the direction. So **each face's nodal forces sum to exactly its share,** to rounding, whatever the mesh's area. FreeCAD divides by the true area and integrates over the mesh's, so its force on a cylinder comes to 0.99715 of what was typed, at 12 elements a turn (the port note, 3.4). The line the force acts along is the mesh's and converges with it. FreeCAD also prints an error where a face's area on the mesh is 1% from its own. That isn't carried: with the scaling it would guard nothing a user sees, and a small round face whose elements were all straightened is 1.1% off with nothing wrong. Whether the mesher put a facet on the right face is 4.1's to check.

**A face two names find is one face** (an upstream edit can make one of two). In a fixture, in a pressure, and in a force shared `total` it's taken once, as a fillet takes an edge found twice, and what the text says is unchanged. **In a force shared `each` it's the study's own error,** since 500 N on each of two names has two readings once they're one face, and nothing would show that an edit had halved the load.

**A `normal` force on a face that isn't flat is refused.** It has no one direction, and on a whole hole it comes to nothing. The refusal hands over the pressure that does what was meant: 500 N over 314.159265 mm² is 1.591549 MPa. FreeCAD takes the first face's direction and says nothing. Allowing it later is free; the reverse isn't.

**2.2 A pressure** is ∫N p n dA over the facets, n dA from the facet's own two tangents, which the same six points integrate exactly. A facet's six nodes are put in the order its own element has that face's in, seen from outside, so n points out whatever order the mesher gave them. **Gravity** is ∫N ρ a dV over the elements, by one fixed rule of degree 5, scaled so the body's nodal forces sum to exactly its mass, as `mass_properties` gives it, × the acceleration. **Each facet and element is summed from its own first corner,** so a load is as exact 10 m from the origin as at it. Summed from places as they stand, it was off by up to 9 × 10⁻¹³ of itself there. That's enough to bend a strip 100 × 20 × 0.05 out of a block by 0.25% of the farthest movement, and nothing would say so. Both reach the deck as nodal forces the core worked out, never as `*DLOAD`, so the core knows the load at every node.

**A study's loads are worked in pairs of doubles,** a force's, a pressure's, and gravity's, from the mesh's own places, each taken from its facet's first corner, with the facet rule's constants to 32 digits. The deck has each load as the nearest double; what a solve misses is worked against the pairs (7.4). A correction is only as right as the loads it corrects to: a plate 0.07 mm thick, held by a corner and pressed on both faces, has two loads of 1.8 × 10⁶ N that nearly cancel, and is given 0.16% off from doubles and 3 × 10⁻⁸ from pairs.

**2.3 Where fixtures meet.** A node on a `fixed` face is fixed, whatever else holds it. A node on rollers is held along the directions their normals add up to, by one rule, which the whole body shares:

- **Held directions are built one normal at a time,** in the document's order: fixtures as written, faces as listed. Start with none. A face's unit normal, the kernel's, **adds a direction when its part square to those already held is longer than 10⁻⁶** (**W6**); the direction added is that part, made a unit. Otherwise it adds none. Opposite normals are one direction.
- For the body, every roller's faces are gone through. At a node, the faces that node is on.
- **Nothing is snapped:** a normal that counts is used as the kernel gave it, made a unit to the last bit. But without the limit, two faces in one plane whose normals differ in the last bit would hold a third direction along the edge they share, made of rounding: a bar at 100 MPa then reads 84 to 114, in perfect balance.
- The length is the sine of the angle, so for two faces the limit is 10⁻⁶ rad between them. **The order can matter** where three or more normals lie within 2 × 10⁻⁶ rad of each other. That takes faces set a millionth of a radian apart on purpose, and the answer is the same every time for one document.

**2.4 Is the body held?** Worked from the fixtures alone, with no mesh, always on (question 13).

- With any `fixed` face, it's held. Otherwise 2.3's rule gives the directions held, and what's free is square to them:

  | Directions held | Free |
  |---|---|
  | none | slides along X, Y, and Z; turns about X, Y, and Z |
  | one, along n | two slides across n, and the turn about n |
  | two | the slide along the line they share |
  | three | nothing |

  The table is exact because a face has area: one flat face stops the two turns that would tip it. It stops being true the day an edge or a point can be held.
- **Each free motion is named and is data:** *Slides along Y*, *Turns about Z*, *Slides along (0.8, -0.6, 0)*.

  ```json
  {"body": "p0000001", "motion": "slide", "axis": "y", "direction": [0, 1, 0], "point": null}
  {"body": "p0000001", "motion": "turn", "axis": "x", "direction": [1, 0, 0], "point": [18.019555, 20, 13.014015]}
  ```

  `direction` is a unit vector whose first component over 10⁻⁶ in size is positive, so a rounding never settles its sign. `axis` is given within 10⁻⁶ rad of one. `point` is the body's centre of mass. Where two slides are free: first each global axis in their plane, in x, y, z order; then the first of x, y, z that isn't along n, less its part along n; then n crossed with that. Slides come before turns.
- **A free motion refuses the run,** even where the loads cancel. `ccx` "finishes" such a solve: with 10¹⁰ mm of movement beside stresses that look ordinary, or with the right stresses and a made-up movement (the solver study, 4). There are no soft springs: an answer that rests on a spring nobody asked for isn't exact.
- **Two rollers closer than the limit are told so,** in the `cause` of the free motion's row (10.3): *Roller 1's {face} and Roller 2's {face} are 0.000003° from parallel, too close to hold p0000001 between them*. It's said of the face whose normal came nearest to adding a direction, where that angle as shown isn't 0.000000°. Where two directions are held already, what a third face came near to holding is the line they leave, and the angle is to that: *Roller 3's {face} is 0.000003° from parallel to the line that Roller 1's {face} and Roller 2's {face} leave free, too close to hold p0000001 along it*. A face all but parallel to one of the two, and no nearer to that line than they are, isn't told of.
- If any fixture has an error of its own, nothing is said of motions: the fixture's error is the cause.

## 3. What stops a run, and what only warns

**The cut:** `check` lists what the document says that's *false of the model*. What a run still *needs* is said by the study's own read. What a run *found* is said by its result. So a study half set up says nothing in `check`, and a part's check doesn't go red because someone began one.

The `study` read has one list of the first two, **`stops`,** with `stops_total`: the problems as `check` orders them; then the feature at fault where the body didn't build; then the needs, as material, fixtures, loads. `run_study` refused answers these same rows, and so does `export` of the deck. The rows are in section 10.

`check` lists a study's problems after the features' and the joints', studies by ID, each study's own in the order of its text.

**Before a run, one warning,** in the read's own list and never `check`'s: `load_on_held_face`, a load on a face held the way it pushes. That's any load on a face a `fixed` fixture holds; and, on one a roller holds, a pressure, a `normal` force, or a force whose direction is along the roller's normal by 2.3's limit. It does nothing there.

- **No load is a stop,** and so is one that can't act because every face it's on is held that way. FreeCAD allows it on purpose, but a solve of zeros reads as a part under no stress.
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
| `ccx` | a program of its own, beside the workers | CalculiX 2.24 built from source with SPOOLES, on one thread, by the recipe's compilers and flags, on each platform's own math library (section 15) |

**`ccx` is a separate program** for three reasons: it ends its process in some 1,200 places, its results are files, and most of its sources grant the GPL's version 2 with no later one, which can't be linked with Silico's AGPL-3.0-or-later (the solver study, 1; a reading, not legal advice). It ships with its source, or an offer of it, and without `cubtri.f`, whose terms are non-commercial. **Nothing under the AGPL may go into its binary either, so the `libm` shim isn't linked into it** (`third_party/occt/libm-shim` is Silico's own, under the AGPL): `ccx` calls each platform's own math library, and section 15 says why no answer depends on it (Fable, 2026-12-24, the maintainer's veto open). What's Silico's in building it, two patches and the scripts of `third_party/calculix`, is the repository's until the maintainer grants that directory under GPL-2.0-or-later; until then no `ccx`, compiled or linked, goes into a release, an artifact, or CI's cache.

**4.1 `Op::Mesh`.**

- **In:** the bodies' shapes as the BinTools bytes the core holds, never STEP, which changed the faces of 14 of NIST's 29 parts; and four numbers: `size`, `least`, `per_turn`, `growth`. The worker has no defaults, so the request is all a mesh depends on, but for the cap on nodes, a constant of the protocol's (5.3).
- **Out:** the nodes as doubles; the ten-node elements in `ccx`'s order (the port note, 2.2); each boundary facet's six nodes, body number, and face number; and each three-node piece of a body's edge with that edge's number (**W12**). A mesher that fails gives its own words and the faces it names, by number.
- **The core checks every mesh** before anything reads it: at least one element; every node finite and in an element; each edge's midnode one and the same in every element that has the edge, which proves the order, and no other edge's and no corner, so straightening one edge bends no other (5.2); every facet the face of exactly one element; every other element face shared by two; the elements joined by the faces they share into one piece, since a body meshed twice over passes everything else and halves its stresses; every edge piece on facets of the faces that edge joins; two facets that share a side on one face, unless an edge's piece lies there, so a facet given another face's number is found; no face of the body without a facet; and, once folded elements are straightened, the two elements that share a face on opposite sides of it, since one folded back over the next passes everything else.
- **An edge with no piece is taken.** Where facets of two faces meet there has to be a piece, so one that joins two faces and has none is so short that the mesher left it out. A pole and a cone's tip are edges too, of no length. What reads the pieces, as `stress_at_corner` does, finds nothing there.
- **A piece is checked by its faces alone,** so three mistakes aren't found here, and the mesh worker's own tests have to find them: a seam's pieces left out; a piece of a seam, a pole, or a cone's tip on any side inside its face; and a piece given the number of another edge that joins the same two faces.
- **No search by distance, anywhere.** A node is on a face because a facet says so. A whole table of FreeCAD's fixes is the cost of the search (the port note, 6.2).

**4.2 `Op::SolveDeck`** (`Op::Solve` is a sketch's).

- **In:** the deck's bytes; the private directory; where `ccx` is; which files to send back; and the most memory `ccx` may hold, as a share of this machine's.
- **Out:** how `ccx` ended, a code or a signal; what it printed, the first 16 MiB of each stream and how much there was; each file, whole or absent; and the directory's free space. More printed than is kept gives no answer, since what was dropped could be the complaint that tells a refused deck.
- **The core makes the directory,** the user's alone, and removes it whatever happened to the worker. The worker removes it when the core has gone, or may have: when it's asked to end itself. A core that dies before the worker has read the deck leaves it, empty.
- **The environment** is cleared, then `OMP_NUM_THREADS`, `CCX_NPROC_EQUATION_SOLVER`, `CCX_NPROC_STIFFNESS`, `CCX_NPROC_RESULTS`, and `OPENBLAS_NUM_THREADS` are each 1.
- **Killing.** `ccx` outlives a parent killed by its process ID, which is how `worker.rs` kills today. So the core starts this worker in a process group of its own and kills the group, which took `ccx` with it in 4 to 26 ms (measured). It signals the group before it reaps the worker, since an ID that's been reaped may be someone else's. The worker kills `ccx` alone, past its memory or when the core has gone: it's in the group itself, and has the figure to report or the directory to remove. Asked to end (SIGTERM, SIGINT, or SIGHUP), it kills `ccx` and removes the directory before it does, since what asked it may have asked the core too. Nothing can be done about a SIGKILL to both at once.
- **Its socket.** A worker's socket reaches it open across an exec, and no worker has started a program before. `ccx` would inherit it and hold it open, so a worker that crashed would look alive until `solve_seconds` ran out. The worker therefore closes it to what it starts, and watches it during the solve, which the shared request loop doesn't do today. When it closes, the core has gone: the worker kills `ccx`, removes the directory, and ends.
- **Memory.** The worker samples what `ccx` holds every 250 ms, **compressed and swapped pages counted:** the physical footprint on macOS, and the resident and swapped memory together on Linux. Resident memory alone stops growing once a process swaps. Past the bound it kills `ccx` and reports the figure, the bound, and the time. The share was the core's, so the worker decides nothing. On macOS the footprint takes a system call that safe Rust doesn't have here: **invariant 8's words, a dependency, or running macOS's `footprint` program, are the maintainer's.** The machine's memory can come from `sysinfo`. The recommendation is the call, in `silico-simulation` alone, named in the invariant as `silico-worker`'s is.
- **Floating-point traps:** `ccx` starts with the worker's, which are off, and turns none on (a check of its imports holds that, as OCCT's does).

**4.3 All of them or none.** `silico serve` and `silico study` start only with all six workers and `ccx` beside them, naming each one missing and where it looked, as they do with four today: an installation without one is broken. The app does too once it has the workspace, which is the GPUI app and never the egui one. It has a cost: from then on every test that starts `silico serve` needs `ccx` built in its lane.

**4.4 Requests are bytes that fit a frame** (512 MiB). By arithmetic, a deck at the cap of 1,000,000 nodes is about 125 MB, some 93 MB more with gravity along a slanted plane, and its results about 92 MB. A test proves it with a made mesh, gravity along a slanted plane, and no solver (**W8**). The deck also names the nodes of each fixture and load, once for each, so 1,000 of them on one large face would come to gigabytes. What bounds that is W8's too, and is settled before a command writes a deck.

## 5. The mesh

**Elements are ten-node tetrahedra (C3D10), midnodes on the curved surface, and nothing else is offered.** A four-node tetrahedron moves 21 to 65% too little and looks right (measured).

**5.1 Sizes.** Constants, each a number in the request, in the mesh's key, and in every read:

| | Value now | |
|---|---|---|
| `size` | the document's | the greatest element, mm |
| `least` | `size` ÷ 5 (**W2**) | without one, Gmsh crashed on four of NIST's 29 files, failed on 12 more, and tore four; with it, it meshed all 29 |
| `per_turn` | 12 (**W2**) | elements round a full turn of a curve |
| `growth` | 0.3 (**W2**) | how much larger an element may be for each mm away from a small one, in mm. Gmsh limits it along edges alone, by `Mesh.SmoothRatio`: SIM.4 measures how it can keep to it in faces and the volume |

**Choose them as if they were format.** Once documents hold `mesh.size` alone, these are what those documents mean.

**5.2 Folded elements are straightened, and said.** A second-order element can fold where a curve is tight: 5 of Netgen's 22 meshes at its defaults had one to four. `ccx` solves such a mesh and answers with 1.09 or 1.29 times the movement, in perfect balance (measured on a 10 mm cube: 1.29 with a midnode 4 mm out of place, 1.09 with one element's corners swapped). That looks right, so it must never arrive.

1. An element is bad if its Jacobian's determinant isn't above 0 at any of fourteen points: its ten nodes, and the four `ccx` integrates at.
2. A pass finds every bad element, then sets all six midnodes of each to the middle of their edges. Finding first and moving after keeps the elements' order out of it.
3. Passes repeat until one finds none. An element still bad with six straight edges is inverted, and the mesh fails, naming the faces it touches. So it does where a midnode is too far from the middle of its edge for the distance to be worked out, over 10¹⁵⁴ mm.

The user wrote a size, not a mesh, so this fixes up no value of theirs. **It's always in the read:** how many elements, on which faces, and the farthest any node moved.

**5.3 Two bounds,** each a key of `version`'s limits: `study_nodes`, 1,000,000 nodes counted and never estimated, and `mesh_seconds`, 900 (**W8**). The first is a constant of the protocol's, which the worker reads too: where the skin alone has more, it stops there. The second is also what ends a mesh that never stops: Gmsh's of a sweep that touches its axis was still going at 300 s.

**The mesher is Gmsh 4.15.2** (**W1**, docs/study/simulation-mesher.md), linked into the worker by the recipe, on one thread, its own copy of Netgen's optimizer on.

- **It meshes real parts.** At the automatic size it gave a sound mesh of 325 of 327 test shapes, all 29 of NIST's files among them, and at twice it, of 28 of the 29. Netgen 6.2.2602 gave 322, 28, and 12. Gmsh's 29th came back torn, with no error: 4.1's check is what finds it.
- **A solid with a whole torus face,** which it refuses, is meshed on a copy with its closed faces cut in two. The worker sees that in the shape, before the first try and not after a refusal, so the request is still all a mesh depends on. SIM.4 tries it as a rule.
- **Its elements** are nearly as well shaped as Netgen's at the same `least`. It makes twice the nodes, in about the same time.
- **It gives the same bytes** on Linux and macOS, for every shape both meshed from the same size, and run after run with other meshes beside it (**W16**, runs 51671814253 and 51726020340).
- **Two of its directories aren't free software,** and the build leaves them out: `contrib/blossom`, "granted only for use within the Gmsh system", and `contrib/untangle`, "freely available for non-commercial purposes".

Nothing in this section is one mesher's own but how `growth` is kept to.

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
- **Set names are fixed words.** `E1` and `M1` are body 1's, so a second body will add sets of its own and leave these as they are. `H<n>` and `L<n>` are the study's *n*-th fixture and load in the document's order; gravity, which is on every node, has no set. They're declared for whoever opens the deck and used by nothing, since a node on two fixtures has one row (**W11**). A set's lines hold 16 numbers each, `ccx`'s most. A set with no node, a fixture's node that nothing holds, or a `fixed` one's that isn't held every way, is a bug and never written: the part would be solved without it, and balance.
- **A roller at a slant** is written in the global axes, from the directions a node is held in by 2.3:
  - Held in one, n: the component where n is greatest is given by the other two, `n₁u₁ + n₂u₂ + n₃u₃ = 0`, an `*EQUATION` with that component first.
  - Held in two: what's left free is t, square to both. The component where t is greatest is free, and each of the others follows it, `uᵢ − (tᵢ ÷ tₖ) uₖ = 0`, an `*EQUATION` with uᵢ first.
  - A component that comes out as 0 alone is a `*BOUNDARY` row, as all three are where three are held. So a face square to an axis never makes an equation, and no coefficient is over 1.

  `*TRANSFORM`, FreeCAD's way, would also turn the axes the node's loads are read in, with no warning (measured, run 51674156077): a loaded face that shares an edge with a slanted roller would need its forces turned too (**W10**).
- **A static deck holds no density,** since gravity is nodal forces. A frequency deck has `*DENSITY`, the document's decimal with its exponent moved by 12: 2,700 kg/m³ is `2.7e-9`. Where the fixtures leave a motion free it's moved by *k* more (section 9), and a line of fixed words says so: `** Density is 1e5 times the material's: this deck's eigenvalues are 1e-5 of the part's`. Its step is `*FREQUENCY, SOLVER=SPOOLES` and the count alone. FreeCAD writes limits of 0 and 10⁶ Hz beside it, and a low limit of 0 leaves out every eigenvalue under 0, which are some of the free motions section 9 counts (read in `writeev.f`).
- **Numbers.** `ccx` reads 20 characters and drops the rest without a word: `1.234567890123456e-05`, 21 characters, was read as 1.23 (measured). It does that to a load, a coefficient, and a material's number, and stops on a node's place that long (read in `nodes.f`). So each double is written as the shortest decimal that reads back as it. Where that's over 20 characters, plain or with an exponent, it's rounded to the most digits that fit, **and the core takes the double that text reads as,** so the two never differ. The narrowest case is FreeCAD's, `-1.234567890123e-102`, exactly 20 (**W10**). The modulus, Poisson's ratio, and the density are the document's own decimals, not doubles.
- ASCII, `\n`, a last newline, and `*END STEP`: a deck cut short exits 0 with no results. No time and no version, where FreeCAD's holds the time.

**A user can read it.** `export` with `format` `inp` writes the deck byte for byte, and its answer says which set is which fixture or load (section 12). The deck's form is no contract.

## 7. The solve, read and judged

**7.1 `ccx` is asked for the movements alone,** `U` at every node, by `*NODE OUTPUT, DOUBLE`, which gave its own doubles bit for bit (measured, run 51660875699). **The core works out the stresses** from them. Three things follow:

- The check below then proves that `ccx` solved the system the core meant, its nodes, their order, its material, and its loads, to as many digits as the part leaves (7.4). Read from `ccx`, the stresses and the movements would be two files nothing ties together.
- Integration-point stresses come only as seven digits of text, or in a restart file whose layout is private to one version. Neither is read.
- `RF`, the nodal forces, isn't read either: they're the core's own, less the load.

It asks less of a worker and decides more in the core, so invariant 2 holds. The solve itself stays `ccx`'s: the core solves no matrix, and assembles none but its diagonal, which the check needs (7.4). **The arithmetic is written from the formulas here, never from `ccx`'s Fortran,** which would join GPL code to Silico's.

**7.2 What the file must be:** `ccx` exited 0 and said it finished; it printed no `*ERROR` and **no `*WARNING`,** since none of the solver study's linear or modal decks gave one (run 51666150508); the end mark is there, which a full disk leaves out with exit 0; the node block is the core's own, bit for bit; every node has its movement once; and every value is finite. `ccx` does warn where every node is held every way, as a small block's are with all its faces fixed, since that leaves it nothing to solve (read in `mastruct.c`). Nothing can move then, so the core answers it with zeros and sends no deck.

**7.3 The arithmetic,** in one fixed order, with no `mul_add` and no `powi`:

- The four points of a C3D10, `(a, b, b, b)` and its three other orders, with a = (5 + 3√5) ÷ 20 and b = (5 − √5) ÷ 20, each of weight 1/24. They're the points `ccx` 2.24 integrates its stiffness at (read in `gauss.f`, where they have 15 digits).
- The strain is the symmetric part of the movement's gradient; the stress is λ tr(ε) I + 2μ ε, λ = Eν ÷ ((1 + ν)(1 − 2ν)), μ = E ÷ (2(1 + ν)).
- A node's internal force is ∫Bᵀσ dV over its elements.
- **To the nodes:** in each element, the one linear field through its four points. At a corner that's A × its own point's stress + B × the other three's sum, A = (1 + 3√5) ÷ 4 and B = (1 − √5) ÷ 4, or 1.9270509831248424 and −0.30901699437494745, which are `ccx`'s constants unrounded; at a midnode, the mean of its two corners.
- **Averaged** at each node, midnodes too, as the plain mean over the elements that have it: `ccx`'s rule, and so FreeCAD's (the port note, 4.4). The von Mises stress is of the averaged tensor: √(((σx − σy)² + (σy − σz)² + (σz − σx)²) ÷ 2 + 3(τxy² + τyz² + τzx²)). Each node also keeps the least and the greatest of its elements' own, so what an average hides is in the read.

**Two sums do go from the origin,** though a load's don't (2.2), and each costs only what's shown:

- **The Jacobian,** here as in `ccx`. The two round apart, so their stiffnesses do, and R counts just that, as the shape's part (7.4). Its 16 was measured so. Taken from a corner, the core's would round less and `ccx`'s as much as before, so an answer would miss by about as much. It puts a stress off by some 10⁻¹¹ of itself 10 m out (by hand).
- **A reaction's moment** (7.5), summed about the origin and then moved to `about`. That's off by some 10⁻¹² of the force × the part's size 10 m out (by hand), six digits of it are shown, and nothing is solved from it.

**7.4 An answer counts only if it balances, and every answer is solved again for what it misses.** At every component nothing holds, the internal force must equal the load the core put there, to rounding.

**What rounding is worth here is worked out, not chosen.** A thin part moves far under a small load, so its forces are small differences of large numbers. Over the loads, a sound solve of a block misses by 10⁻¹⁴ and one of a 0.3 mm strip by 10⁻⁵, whatever the solver: no one limit fits both. So each component has its own, **R,** the most that a rounding of one part in 2⁵² can change its internal force by. It's worked in the same loop as the force, on sizes (each number's absolute value). At each of an element's four points, with J the Jacobian, G the shape functions' gradients, u the movements, x the nodes' places, g = Σ u ⊗ G, σ the stress, H(a) = |λ| tr(a) I + μ(a + aᵀ), and for each node k:

- **the movements' part,** weight × det J × H(Σ |u| ⊗ |G|) · |G_k|;
- **the shape's part,** since the core and `ccx` each work out J by sums of their own, which differ in the last bits, and that difference multiplies the whole movement: with E = Σ |x| ⊗ |∂N/∂ξ|, P = E · |J⁻¹|, and t the trace of |J⁻¹| · E, weight × det J × (H(|g| · P) · |G_k| + |σ| · (|G_k| · P) + t |σ| · |G_k|);
- and the size of the load there. **R is 2⁻⁵² times their sum.**

**S** is the sum, over the nodes, of the length of each one's load on the components nothing holds.

**The balance judges every answer that's given.** Both of these hold of it:

- **Each free component balances:** its miss, internal force less load, is at most the most of three: **16 × R** there; 16 × **the mean R about it,** which is over the free components of an element the node is in, the one with the greatest; and **10⁻¹² × S.** At a node a roller holds at a slant, the same along each free direction t: |t · miss|, and Σ |t| R for R.
- **Each held row is kept, in each of its solves:** for every row the deck writes, |row · u| is at most 16 × 2⁻⁵² × Σ |row × u|. For a plain row that's exactly 0.

**But a first answer that doesn't balance is no proof of a fault, and one that does may be wrong:**

- **A thin part's answer balances, and rounding has moved it.** A strip 500 × 10 × 0.2, fixed at one end and pushed down at the other, comes 0.66% off the hand's figure, and no force of it misses by more than 0.61 times what one rounding is worth there.
- **A sound solve can miss by 125 times what's allowed.** Take a strip 49 × 21 × 0.007 out of the side of a block, its far end held as the block's base is, and 7 N on its top. It moves by metres, and what its forces round by reaches the block's nodes through the solver, where nothing near them is that large. The first answer is 1.6% off. Corrected twice, it's 4 × 10⁻⁶ off, and balances to a seventieth of what's allowed.

**Every answer is solved again for what it misses.** No reading of the part says how far rounding has moved its answer: a line on how thin it is failed twice on the next kind of body tried, and a block that two rollers barely hold isn't thin at all. What a second solve moves is the measure.

1. **Solve the study.** Every solve, this one and each after it, is held to the load it was given. One that misses it by more than a direct solve's rounding can leave, or doesn't keep a held row, is a fault. A fault is told only once the known answer (below) has passed: it's asked then if it hasn't been, whatever `long` is, and where it's refused, the study is refused in its words. One that reads over 1,000, where 16 is the most a direct solve can leave, is a fault there and then.
2. **Where `long` is over 10,000, the solver is asked for an answer that's known, and then for exactly what it missed of it** (below). If it misses over 3% of that again, the study is refused, there and then.
3. **What the answer misses the study's loads by** is the next solve's load, on the same mesh, held the same way. The loads and what's missed are worked in pairs of doubles. What comes back is a correction, and is added on.
4. **The sum is given** if that correction is at most **0.1%** of the greatest movement and of the greatest stress, each by components, and the balance passes the sum. R and S are the first answer's.
5. **If not, 3 and 4 once more.** A study is solved three times at the most, and asked the known answer's two questions once. Then it's refused: as rounding where the last correction is over 0.1%, and where it's under and the sum still doesn't balance, in words true of rounding and of a fault (10.4).

A first answer that misses nothing, to the last bit, is given as it is: there's nothing to solve for.

**`long`** is how many times as long as its thinnest element a mesh is: the diagonal of the box about it over the least height any element's corners have. It decides nothing but whether a study with no fault is asked for the known answer.

Every solve is judged against its loads **as its deck's text reads them** (section 6). A correction's loads have as many digits as a double does, 17, and the text of a small force has room for fewer: 15 or 16 under 0.01 N, and 14 where it's negative and under 10⁻⁹. So a stout part's later solve can miss that difference by more than its rounding.

**Why a correction can be believed.** Where rounding holds a way of moving with a stiffness d, and the part holds it with k, a correction leaves d ÷ k of what it moved. A correction of 0.1% where d ÷ k is a hundredth leaves 10⁻⁵. Of 771 bodies held to their true answers, 15 were over 0.1% off as first solved with a `long` of 1,500 or less, the worst 0.24%. Corrected, 767 are given, the worst 2.5 × 10⁻⁵ off, and 4 are refused.

**Where it can't,** d is over k: rounding holds that way harder than the part does, the correction moves it by next to nothing, and that passes for agreement. A thin strip isn't such a body, since it has a ladder of ways to bend and one of them always moves by hundredths: it's refused. Two are:

- **A piece that hangs from the rest by a hair.** Two blocks 40 mm across, pressed alike, joined by a neck 10 mm long and 0.0027 mm square, are given 52% off after corrections of 0.05%. Of 114 such bodies 47 are given wrong, by 2% to 43 times the greatest movement; on the mesher's own meshes, 2 of 24, with webs of 0.00005 and 0.00002 mm; of 160 more, drawn to be hard for what follows, 77; and of 600 joints lying any way up, 521. Mostly it's where the piece sits that's wrong: in 32 of 40 every stress is within 0.1%.
- **A body that two rollers barely hold,** leaning together by 10⁻⁸ rad or less: 2% to 8% off. Section 2 takes rollers within 10⁻⁶ rad for one, so no such study is solved (**W6**).

**An answer that's known** stops the first. The solver is asked to move the whole part as one piece: every node by U × ((1, 1, 1) + (1, 1, 1) ⨯ (x − c) ÷ h), a move along (1, 1, 1) and a turn about that line, with U the first answer's farthest movement, c the middle of the box about the mesh, h half its diagonal, ⨯ the cross product, and 0 along what's held. The loads that do that are the stiffness times it, worked in pairs. What comes back, less what was asked, is what the solver missed.

**How much it missed isn't judged.** Along a joint's soft way that is a sum of roundings of either sign. On 521 joints lying any way up that are given wrong without this, it was under 10% of U on 9 and under 1% on 1.

**The solver is asked for what it missed,** by loads of the stiffness times that, in pairs. What it misses again, at its greatest component, over the first miss's greatest, is the share missed again. Along a way that rounding holds with d and the part with k it's d ÷ (k + d), and that is what each correction leaves of what was wrong along that way. **Over 3%, the study is refused.** A first miss of nothing leaves nothing to ask, and passes. Both are solves of their own, held to their loads as any solve is, and their answers are thrown away.

- **Why 3%.** A way kept to a share s is first solved wrong by s of what the load puts along it, and the two corrections a study has bring that within 0.1% only where s is under √0.1%, 3.2%. An answer can be over 0.1% off after a correction of 0.1% only where s is over 50%.
- **Measured.** Of 643 bodies given wrong without it, 642 read 95% or more and one 31%; of 35 more, pieces hung near a held end, the least reads 41%. Of 419 given rightly past 10,000, 407 read 3% or less: thin bodies 0.03% at the median, 14 stout blocks with a sliver layer 5 × 10⁻⁸ at the most, five of NIST's meshes 8 × 10⁻¹¹.
- **What it refuses that's right:** of those 419, six thin strips out of a block (3.4% to 7.2%), two stout arms on leaves 0.008 and 0.024 mm thick (10.7% and 3.8%), a neck of crossed walls 0.00012 mm thick (11.6%), and three joints a hair thick that their load doesn't push (100%), which are right only for that.
- **And a piece hung on a joint the solver half holds, where the load hardly pushes it.** Of 69 such that corrections bring within 0.1% of the greatest movement, 47 read over 3%, up to 72%. On those the piece itself is over 1% of its own movement out of place on 15, and 27% at the most; on the 22 that read 3% or less, 0.17% at the most. So a joint like that is refused whatever its load.
- **It's asked past 10,000.** The least `long` of a wrong answer is 17,450: a block on a wire wound in 8 legs, 1.2 mm from the held end of a bar 400 mm long, 0.20% off. By hand the same body is 0.1% off at some 13,000 on the largest meshes. Of 117 pieces hung near a held end and drawn under 14,000, none is given over 0.075% off. Nine of NIST's 30 meshes are past it. Asked of every study it would cost each two solves and refuse a block on rollers at the holding limit, which reads 4.9%.

**What this can't see,** and nothing here does:

- **A soft way in a mesh whose `long` is 10,000 or less.** Nothing is asked there. An answer given after a correction of 0.1% is off by at most 0.1% times d ÷ k. Of 48 pieces hung near a held end and drawn there, none is given over 0.015% off, with the piece itself up to 4.6% of its own movement out of place. A wire wound in more legs gets further under for the same d ÷ k; those drawn were refused as unsettled.
- **A way that moving and turning the part as one piece doesn't reach.** None is known: hinges set square to (1, 1, 1), three blocks in a row, a block between two held ends, and a neck that twists were each seen.
- **Luck.** The first miss can hold almost none of the lost way and much of a way the solver mends, and then the share missed again reads low. One of the 643 read 31%, and none besides under 95%. By what the 521's first misses hold of ways the solver mends, about 1 such joint in 46,000 would read under 3%, and 1 in 14,000 of hinges 2 mm wide. A part that also has a sound thin member is likelier: beside the worst of 286 measured, 1 in 450.

**What a direct solve can leave of its load,** at a free direction i, is the greater of 16 × R there and

> 2⁻⁵² × √kᵢᵢ × √(Σⱼ kⱼⱼ uⱼ²)

with k the stiffness's diagonal and the sum over every free direction. **It's a model, and not a bound.**

- **What's proved** of a direct solve in doubles is that the entry it works with between i and j is wrong by at most some multiple of √(kᵢᵢ kⱼⱼ), whether or not the two share an element, and that multiple grows with the size of the matrix.
- **What's assumed** is that the multiple is 1, and that the errors add up as if they had nothing to do with each other. That's how rounding behaves, and nothing promises it.
- **Where rounding has lost a way, a solve for what was missed can read past the limit.** Two wires wound in 8 legs, whose share missed again is 101% and 147%, read 15.5 and 17.6 on such solves and 0.8 at the most on their first; six necks read 4.8 to 7.8. What's solved for there lies along the lost way, and the miss is the rounding's whole hold on it. On bodies that pass the known answer no solve read over 2.0. On wires wound in 32 to 128 legs a first solve reads up to 17.3, and a question's up to 32.4; it grows with the legs.
- **Between 16 and 1,000 the reading alone doesn't say which.** Rounding that has lost a way has left up to 32.4 on a wire wound in 64 legs; a mistake in every deck has been made as small as 23,687. So over 1,000 is a fault, there and then. From 16 to 1,000 the known answer is asked: if it passes, it's a fault; if not, the study is refused for rounding, in words that say it may be a fault. A mistake in every deck that left every solve under 1,000 and made the known answer miss over 3% again would be blamed on the part. None has been made.
- **What it leaves out, measured:** where a row comes in the solve. On a mesh, the hundredth of the forces that miss most in two studies miss more in the others too, their mean square 1.9 times the whole's at 1,815 nodes and 6.2 times at 164,565. That is the growth with size that the proof has and the model doesn't. Those rows' own readings fall with size, 0.42 to 0.21.
- **It's for `ccx`'s `SPOOLES`,** which factors in doubles. A solver that factors in single precision and refines, or moves a small pivot, needs its own, so changing `ccx`'s solver opens this again.
- **Parts tied together need another diagonal,** the one of the system that's solved, once the ties are folded into it. Where a fine stiff face is tied to a coarse soft one the elements' own is too small at the coarse nodes. That's open until ties are built.

**It only tells a fault from rounding, and never what may be given.** The sum is over the whole body, so a limp strip loosens every node of the block it's cut from: beside a strip 1 mm thick, a load of 10⁻⁴ N lost whole from the block would pass.

**What it rests on: 2,921 bodies, each held to its true answer** (**W5**), its corrections carried on till they came to nothing. They're blocks, plates, tubes, folded sheets, loosely held blocks, and strips out of blocks, drawn at random and meshed in rows, of up to 159,057 nodes. In 2,661 the corrections settle. A harness of its own, in Python and not in this repository, measured them. The rule was another then, which gave an answer as first solved where two readings of the part had no doubt of it, and corrected the rest as every answer is now. In the 2,661:

| | Bodies | The worst |
|---|---|---|
| given corrected, 1,461 once and 480 twice | 1,941 | **0.015% off** |
| given as first solved, with others whose true answer is known | 767 | **0.026% off,** none over 0.03% |
| of those, solved again since by this rule, and given | 483 | 1.3 × 10⁻⁷ off |
| refused as rounding, though they settle | 252 | the nearest 0.6% off as first solved |
| told of a fault | 0 | |
| the 260 that don't settle, all refused as rounding | 260 | |

- **1,120 of those bodies were drawn after the rule and its limits were fixed,** by limits fixed with it, and none failed them: 884 given, the worst 4.6 × 10⁻⁵ off as first solved and 3.1 × 10⁻⁵ corrected; 101 that settle refused, the nearest 2.8% off; 135 that don't settle, refused.
- **0.026% and 0.015% are the worst seen, not what's promised.** On a foil that rounding alone bends, up to a quarter of the last correction is left in the answer.

**What the balance reads,** as a multiple of what one rounding is worth, 16 the most that passes: at most 3.3 on any answer given to these bodies. The cases of section 16.1 read at most 1.04, thin or stout, a metre from the origin, under gravity, or on rollers, and 1.02 at 202,005 nodes; LE10 at most 1.45, from 7,293 nodes to 102,951. A sound first answer has read 9,852. By what a direct solve can leave, no sound solve reads past 4.2, first or later.

**The most a sound first answer reads, of a stout body, is where two rollers barely hold it one way** (**W6**), leaning together by 10⁻¹ rad to 10⁻⁴: 3.4 at 11,067 nodes, 6.3 at 90,687, and 9.0 at 164,565, about the largest block that half of 16 GB takes (7.6). It grows as the nodes to the power 0.4 to 0.6, so by scaling it passes 16 at 450,000 to 700,000 nodes. Corrected, it's back to a few.

By what a direct solve can leave, their readings fall with size, and the worst of one solve wanders by a half. Over 28 first solves the root mean square of a solve's readings goes from 0.24 at 1,815 nodes to 0.052 at 164,565, as the nodes to the −0.35; the worst is 1.5 to 1.8 at 1,815 nodes and 0.9 to 1.4 at 164,565, where one study's three solves read 1.39, 1.05, and 0.85.

**Why the balance isn't R alone.** A force can have more rounding than its own sums show:

- **In a thin part, its neighbours'.** On a plate 199 × 128 × 0.483, held at a corner and pushed at its far end, a force misses by 108 times its own R, and by 0.7 times the mean about it.
- **Where nothing near it moves, the loads'.** A plate 120 × 80 × 12, ν 0, pressed together at its free end by 1,000 N on each side, stands still everywhere else. A force there misses by 167 times its own R and 106 times the mean about it, and the most any force there misses by is 10⁻¹³ N.

**What that lets through.** The mean gives a force what one beside it has already. And 10⁻¹² S is each force's: with 1,000 N on a block, 3 × 10⁻⁷ N of them left out is seen. What can go unseen whole is a load spread so thin that no node has 10⁻¹² of S: over a thousand nodes, one under 10⁻⁹ of the rest. Of 2,155 faults put in bodies drawn, a load left out, a modulus off by a thousandth in half the body, or two nodes swapped, 174 passed. None of those changed the stress anywhere by more than 5 × 10⁻⁹ of the greatest, or a movement by more than 5 × 10⁻⁶.

**What it proves is worth as many digits as the part leaves.** On a stout bar a modulus or a load off by a part in a million misses by thousands of times R. On a strip 300 × 12 × 0.3 one off by 0.2% passes. So a small error in a modulus or a load shows on a stout part, and on a thin one only one of some tenths of a percent does. **Thinner still, the balance sees less:** on a strip 300 × 12 out of a block, twice the load it should have misses by 1,250 times what a rounding is worth at 0.3 mm thick, 15.9 at 0.1, and 0.9 at 0.05. A load left out misses by 10⁸ times or more on each.

**A fault in a study's first deck can be put right,** since what's missed is worked by the core, against the study's own loads. The answer is as good as any: of 486 faults put in ten bodies, 109 ended in an answer, and the worst of those is 2.3 × 10⁻⁵ off, where the sound study is 2.2 × 10⁻⁵. The others are refused, 312 of them as a fault. One that's in every deck comes back in each correction, so it's refused, or it shrinks with them.

**Nobody is told of that.** A deck that drops one kind of load would do it, where the load is smaller than what a direct solve can leave, as beside a limp strip, and nothing in the answer tells such a fault from a limb's rounding. The answer is right all the same. A larger load dropped is a fault, and no answer. So the tests hold the first answers themselves: every case of section 16.1 and every test of a stout part says whether its first answer keeps the balance, and the few thin ones whose doesn't are listed by name.

- **The result has** `solves`, how many times the study was solved, and `last_correction`, how much the last of them changed its answer, as a share of it. What's asked of the known answer isn't counted. Where that was asked, it also has how much of it the solver missed, over U, and the share missed again, whether or not the study is refused. A study refused by it has besides the most that any of its solves reads against what a direct solve can leave, so a report can be told from it.
- **The log has, for every solve,** which it is, what it reads against what a direct solve can leave, and for the first answer and each sum what it reads by the balance and which of its three parts governs; how much each correction changed the movements and the stresses; how much of the known answer the solver missed, and missed again, where it was asked; and how the study ended. All at the usual level.

**What a balance can't see on any part:** a stress of the wrong sign, or two shears swapped, or a point taken for another, since each is wrong in the same way twice. Three tests with hand values hold those (section 16).

**If a sound case is told of a fault** (**W9**), the step stops and finds which rounding is missing, as three have been found here, or where the core's element isn't `ccx`'s. No limit is widened to pass. There's no way back by `ccx`'s printed stresses: at seven digits they make a thin part miss by thousands of times more.

**7.5 Reactions.** A held node's reaction is its internal force less the load there, along the directions it's held in. A node on several fixtures is shared: equally between the `fixed` ones that hold it; else its reaction is written along its rollers' normals (the smallest such sum, by least squares, where there are more normals than directions), each part shared equally by the rollers with that normal. Two within 10⁻⁶ rad, either way round, are one normal here, the first in the document's order, unless the later one holds a direction by 2.3 that those before it don't. Each part is taken along what's held, so the parts add up to the node's reaction.

**Where two fixtures meet, what they push with together is statics', and what each does may not be.** Rollers that each hold a node a way of their own, as square ones do, each have their own part. But where one of a node's fixtures is `fixed`, or two of its rollers have one normal, or there are more normals than directions, nothing in the solve says which of them pushes there, and the split above is Silico's. So each one's part depends on the mesh a little, and their sum doesn't. A block 60 × 40 × 30, fixed on its end and its base and pushed along its length by 1,000 N, has 671.54 N of that at its end on a mesh of 10 mm, and 671.75, 671.71, and 671.69 at 5, 2.5, and 1.9; and across its length, where the two push against each other, 115.3, 118.3, 119.4, and 119.6 N. **The result says so:** a fixture's row names those that Silico split a part of its push with (`shares_with`, 12.1), and the app writes under both rows `Fixed 1 and Fixed 2 meet, so only their sum doesn't depend on the mesh`.

**Every moment is about one point,** given as `about`: the origin, unless the read asks for another. So the rows add, and the last, `unbalanced`, is what's left, **shown as computed:** 3.1e-9 N where a sum should be 0, never put to 0. The x and y of a force that acts along z read the same way. FreeCAD shows no reactions.

**7.6 Time and memory.** `solve_seconds`, 3,600, for every solve, of which a study takes two or three, one after the other, and two more where it's asked the known answer's two questions (7.4); and `solve_memory_share`, **half this machine's memory** (**W8**). There's no estimate. The solver study would work one out from the matrix, but the core would order the matrix by its own rule and `ccx` by another, so it would refuse solves that would have run. Nor is there a lower cap in nodes: 100,000 nodes took 30 s and 1.8 GB as a plate and 289 s and 4.5 GB as a block, so a cap that suits a block refuses NIST's own parts at the size Silico chose. The bound is needed beside the system's own: macOS doesn't refuse, it swaps until the time runs out. The app and a `silico serve` that solve at once each have their own bound, so together they can hold the whole machine.

## 8. What a result says

- **The highest von Mises stress** and the greatest movement, over every node, each with its place: the point, and the face, and the edge where it's on one, or that it's inside the body. Beside the stress, the least and greatest of the elements that meet there.
- **The least safety factor,** yield over von Mises, and what it's measured against. It's worked out at the read from the document's yield strength as it is then, never kept. Without one it's null, with `safety_factor_problem`, as `mass` is without a density; the read says so before a run too, so a view can draw its row. Where the stress as shown is 0 it's null as well, `the body is under no stress`. No verdict and no target (U12), and never a default strength.
- **The reactions beside the loads** they balance.
- **At `points`:** each place asked for is answered at the nearest point of the skin, by the facets cut into their four flat triangles, the lowest facet where two tie, with its distance, its face, and the values the facet's own shape functions give there: of the movement, and of the averaged stress tensor, whose von Mises stress is then taken. A place far from the body is answered too, and its distance says so.
- **Six significant digits,** rounded once, written as plain decimals however small, as every number of Silico's is: 0.0000476190 mm, not a `Length`'s six decimals. (docs/design/m4.1-command-api.md's *Numbers* gains that. Areas stay `Measure`s, and places and the mesh's sizes `Length`s, to the nanometre.) A stout part's answer is good to all six, but for its mesh. Rounding leaves a thin one's good to three at least, by all that's been measured (7.4). What's said of a number is true of it as shown: the factor is the yield strength over the stress *as shown*, past yield is said where the least factor *as shown* is under 1, and of two nodes equal as shown the lowest-numbered is the place. That's the joint design's rule (4.5).

**Four warnings doubt a number.** They're listed with the result, never by `check`:

| Code | When | `elements` |
|---|---|---|
| `stress_at_corner` | The node of the highest stress is of an element with a node on a **sharp inner edge**: its two faces' outward normals turn toward each other by more than 1° there | the edge |
| `stress_at_fixture` | It's of an element with a node on an edge **where a fixture's hold ends:** between a face a `fixed` fixture holds and one it doesn't, at any angle; or between a face a roller holds and one **no** fixture holds, where the angle inside the body between them is more than 91° | the held faces there |
| `stress_past_yield` | The least factor as shown is under 1 | the faces with a node past yield |
| `movement_large` | The greatest movement is over a tenth of the longest side of the body's box, where the automatic drawing scale would fall under 1. It's a floor: a thin plate is past linear theory when it moves by its own thickness | none |

- The two normals are the kernel's, at the point, by one new request, `Op::EdgeSides`: an edge and a point, answered with each face's outward normal there and the way into each face. A curved facet's own normal is off by about as much as 1°.
- **Why a roller's edge, and when.** Reflected in the roller's plane, the free side beside it makes a notch of twice the inside angle between them, and a notch wider than 180° has no finite stress: so an inside angle past 90° has none. A block pressed on a roller reads 8.89 MPa on every mesh at 90°, and 63, 82, 108, 141 as the mesh is halved at 120° (an emulation's). Between two rollers, two planes of symmetry, the peak is right at any angle, so nothing is said.
- **"Of an element with a node on"** such an edge, the 1°, and the 91° are reasoned, not measured (**W17**).
- **`mesh_coarse` waits** (**W13**). The spread between elements is in every read, but no constant is known that leaves good meshes alone, and a warning's code can't be taken back.

## 9. Natural frequencies

- **What stops it:** what stops a static study, but for loads and fixtures: a missing density does, a free motion doesn't.
- **The free motions come from section 2.4, not from `ccx`,** listed as `rigid` in the same words, each at 0 Hz by what it is. `modes` counts what's above. So `modes: 8` is eight natural frequencies however the part is held, and a free part's first bending mode is mode 1 here and mode 7 in SolidWorks and Fusion, which docs/mcp.md says.
- **`ccx` is asked for `modes` + r,** r the count of free motions: 0, 1, 3, or 6. Its answer is as many eigenvalues, in rising order and finite, each with its shape in doubles (**W14**).
- **`ccx` looks for the eigenvalues *nearest* 1,** in (rad/s)², which is 0.16 Hz, whatever the part (`sigma` in `arpack.c`). It doesn't say so, and it doesn't promise the lowest.

**Every shape is judged by the core's own numbers.** For a shape φ, m = φᵀMφ is its mass, M the body's mass at `ccx`'s own four points; q = φ · f(φ) ÷ m its eigenvalue, f(φ) the internal force by 7.3's loop; and ρ = Σ |φ| R ÷ m what rounding is worth in q, R as in 7.4 with φ for the movement and no load. All three must hold (**W7**):

1. By the deck's density, m is 1 within 10⁻⁶, which `ccx` promises of its shapes. It ties the density, the nodes, and their order.
2. It's a free motion's where |q| is at most 16 × ρ. Any other's q is above that.
3. `ccx`'s own eigenvalue, from its table, times the 10ᵏ below (1 where nothing is free), is within 16 × ρ of 0 for a free motion's, and within 10⁻⁵ × q + 16 × ρ of q for any other's. The two numbers err in opposite cases, so agreeing bounds both.

**Where a motion is free, the deck's density is scaled, so that `ccx` looks well clear of rounding.** A free 10 mm steel cube, at its own density, gets one of three equal frequencies wrong by 2 × 10⁻⁴; at 100, 10,000, and 1,000,000 times the density all are right (measured, run 51687486952). At the cube's own density rounding may be worth 0.4 to 1.5 in a free motion's eigenvalue, by R₀ below, too near the 1 that `ccx` looks around. (An emulation's figure, for 729 and 4,913 nodes. `ccx`'s own eigenvalues came to 0.009 at most.)

- R₀ is the greatest ρ of the body's six rigid motions, three slides along the axes and three turns about them through the mesh's centre, worked from the mesh before the solve. The density is written 10ᵏ times the document's, k the least whole number, under 0 if it comes to that, at which 10ᵏ is at least 10⁵ × R₀. The deck's eigenvalues are then 10⁻ᵏ of the part's, and a line above the density says so (section 6).
- Scaling isn't safe by itself, as the solver study warns: a free steel bar, 100 × 10 × 10, came back with none of its lowest modes and exit 0 at 10¹² times its density. That's far past this rule's scale, which is 10⁴ for that bar. What's trusted is what the next rule finds of the answer, never the scale.
- **Where nothing is free, the density is the document's own.** A held bar's frequencies were right at every density up to 10¹⁰ times its own (the same run).

**The set must be proved the lowest.** It is when exactly r of its shapes are free motions' and the greatest of the deck's eigenvalues is at least 10. No eigenvalue is under 0, so whatever `ccx` lacks is farther from 1 than that greatest is, and so above it. In exact arithmetic 2 would do. `ccx` lost a mode in one run whose greatest was 2.04, and in none at 2.64 or more.

- **More at 0 than the fixtures leave free** is no result.
- **Otherwise it's asked again for twice as many,** the same deck but for the count, until the set is proved. A steel part in millimetres is held to it once, since its eigenvalues start in the thousands. A soft or a long one may not be: a rubber strip asked for one mode would get its second (worked by hand, 16.1), and nothing would say so.
- Each ask has `solve_seconds` and the memory bound to itself, and the stage stays `solving`. It's never for more than the mesh's free components less one, nor than `study_mode_nodes`, 15,000,000, allows: nodes × the count asked, since each mode is 28 bytes a node and the reply must fit a frame. Where twice as many is over a bound, the last ask is for as many as it allows. A set not proved by then is no result.

**What's shown** is the lowest `modes` of those above 0, each as √q ÷ 2π, by the document's density and the core's q, not `ccx`'s seven digits. Two things none of this can see: one copy of two equal frequencies that `ccx` missed, and a frequency so low that rounding swallows it, which reads as a free motion too many, or not at all.

- **A shape has no size and no sign worth reading.** It's scaled so the largest movement is 1. At that node the greatest component is positive; ties, within a millionth, go to the lowest node and then to x before y before z. No stress is worked out.
- **`near`** lists the modes within 1% of one, since modes that close trade shapes with a small change to the mesh.
- A preloaded study comes later. It isn't measured, and `loads` is refused until then.

## 10. Errors and warnings

**One error code is new, `mesh_failed`:** no valid mesh could be made of a study's body at the sizes asked. It has a remedy of its own, another size, and a script can act on that. The solver gets none (the prototype's `solver_failed`). After the checks before a run, a deck `ccx` refuses is Silico's bug, and every other ending is a shortage, a fault, or a result Silico itself refuses. `invalid_result` widens from the kernel's results to any engine's; its string stays.

`feature` is the study wherever nothing else is said. `{study}` is `y0000001 "Bracket under load"`. Every error carries `cause`, `suggestion`, and `candidates` as the contract has them, `ccx`'s and the mesher's words only ever in `cause`.

**10.1 The gate's.** `invalid_input`, the document refused, from the text alone.

| Refusal | `parameter` | Message; suggestion |
|---|---|---|
| `bodies` not one ID | `bodies` | `the study has 2 bodies, and a study takes one until connections join them` |
| `loads` in a frequency study; `modes` in a static one | `loads`; `modes` | `a frequency study has no loads, and this one has 2`; `leave loads out: Silico doesn't yet work out how a load changes a frequency`. An empty list is refused too: `a frequency study has no loads key`. `a static study has no modes` |
| `modes` out of range | `modes` | `a frequency study takes 1 to 100 modes, and this one asks for 101` |
| An ID used twice in a study | `loads.1.id` | as a sketch's, naming the first |
| The same string twice in `faces`; none; one that's empty | `loads.<id>.faces` | as a fillet's edges |
| An `id`, a `type`, a `v`, or `mesh.size.type` set | its path | as a feature's |
| A value out of 1.7's range | its path | `loads.00000002.force must be above 0 and at most 1000000000 N, got -500`; `turn it round with reversed` |
| `along` `normal` on a gravity | `loads.<id>.along` | `gravity acts on the whole body, which has no one normal`; `give x, y, z, a flat face, or a plane` |
| A string, a bare number, or a wrong unit | its path | the materials design's section 5 |
| A member given whole whose `id` isn't its path's; or of another `type` than the one there | `loads.00000002.id`; `loads.00000002.type` | `loads.00000002 is given a load whose id is 00000009`; `give the id its path has`. `loads.00000002 is a force, and a pressure was given in its place`; `remove it, then add the pressure with study_add` |
| A study's `id` malformed, or another thing's | `studies.0.id` | as a material's or a joint's |
| `studies` beside `instances` | `studies` | `an assembly holds no studies yet: make the study in the part's own file` |
| More than a limit | `studies`, `loads` | `the document has 101 studies, more than the 100 it may have` |
| `suppress_feature`, `move_feature` on one | `feature` | `y0000001 is a study, which has no place in the timeline` |

**10.2 The study's, at the rebuild.** In `check` as problems and in `stops`. They block nothing else.

| Finding | Code | `parameter`; `elements` |
|---|---|---|
| A face, a direction's face, or a plane that's gone | `reference_broken`, candidates by M2.8's ranking | `fixtures.<id>.faces.<n>`, `loads.<id>.faces.<n>`, `loads.<id>.along`; none |
| A string that's no face's name; an edge's or a vertex's; an unstable one. `"-z"` as an `along`: `"-z" names no direction`; `give z, with reversed true` | `invalid_input`, in the words a fillet's edge has for each | its path; none |
| A force shared `each` whose `faces` find one face twice: `Force 1 gives each face 500 N, and faces.0 and faces.2 now name one face, {face}`; `remove one of the two names, then check the force: each face listed takes all 500 N` | `invalid_input` | `loads.<id>.faces.<n>`, the later one's; the face |
| `bodies.0` starts no body: gone, not a solid, built on another feature, or used up by a boolean | `reference_broken`, the start to use as its candidate: `p0000002 is a pocket on the body that starts at p0000001` | `bodies.0`; none |
| A face of another body | `invalid_input` | its path; the face |
| A roller's face that isn't flat: `Roller 1 holds a face along its normal, and {face} is a cylinder, not a plane`; `hold flat faces with a roller, or fix this one` | `invalid_input` | the first's path; every such face |
| A `normal` force's face that isn't flat: `Force 1 acts along each face's normal, and {face} is a cylinder, not a plane`; `give it a direction (x, y, z, a flat face, or a plane), or use a pressure: 500 N over the face's 314.159265 mm² is 1.591549 MPa` | `invalid_input` | `loads.<id>.along`; every such face |
| `along` a face that isn't flat | `invalid_input` | `loads.<id>.along`; the face |
| `along` a feature that isn't a plane: `p0000001 is a pad, not a plane`; `give x, y, z, a flat face, or a plane` | `invalid_input` | `loads.<id>.along`; none |

"Flat" is OCCT's type for the surface, as it is for a sketch on a face; there's no tolerance of Silico's.

**10.3 What a run needs.** In `stops` alone, each `invalid_input`.

| Need | `feature`; `parameter` | Message; suggestion |
|---|---|---|
| A material | the body's start; `material` | `p0000001 has no material, which a study needs`; `add one with add_material, then set it on the part or on this body with set_field` |
| `elastic_modulus`, `poisson_ratio`; `density`, with gravity or for frequencies | the body's start; `materials.<id>.<key>` | `p0000001's material a6082t05, "EN AW-6082-T6", has no density, which gravity needs`; `set it with set_field, from the material's data sheet` |
| Every motion held (static) | the study; `fixtures` | `{study}: p0000001 slides along Y and along Z, and turns about X`; `fix a face, or hold it by rollers on three faces whose normals aren't in one plane`. The motions are `free_motions`, and the `cause` says where two rollers are too near parallel (2.4) |
| A load that acts (static) | the study; `loads` | `{study} has no load, so there is nothing to solve`; `add a force, a pressure, or gravity` |

The body that didn't build is `stops`' own row too: the first failed feature's error, as it stands.

**10.4 A run's.**

| Case | Code | `parameter`; `elements` | Held? |
|---|---|---|---|
| The mesher refuses the shape; an element that can't be mended; a mesh that fails 4.1's checks | `mesh_failed` | `mesh.size`; the faces, where they're known. (A mesher that stops after the skin can name the faces it left open) | yes |
| More than `study_nodes`, or `study_mode_nodes`; more modes than the mesh has free components, less one | `invalid_input`, both counts and a size, or a count, that fits | `mesh.size`, or `modes` | yes |
| `ccx` past its memory: `{study}: the solve was stopped at 8.00 GB, half this machine's memory, after 212 s; 120,608 nodes and 75,906 elements need more`; `set a larger mesh.size: fewer nodes need less memory, and a solid block needs several times what a thin part does at the same count` | `resource_exhausted` | `mesh.size` | no |
| `ccx`'s own exits for memory, 16 or 255 with `ALLOCATE failure`, or a kill nobody sent | `resource_exhausted` | `mesh.size` | no |
| Past `mesh_seconds` or `solve_seconds` | `worker_timeout` | null | no |
| The mesher, the worker, or `ccx` crashed | `worker_crashed` | null | no |
| `ccx` printed `*ERROR` or `*WARNING` on a deck Silico wrote | `internal`, its line and those after it, down to a blank one, the cause | null | yes |
| A solve that misses the load it was given by more than a direct solve's rounding can leave, or doesn't keep a held row (7.4): `{study}: the solver's answer to the second solve doesn't balance what it was given: 3 components miss by more than a direct solve's rounding can leave, the worst by 2.6 times that`; `this is a fault in Silico or its solver, not in the study: report it with the deck, which export writes`. The cause: `node 812 misses the load it was given by 4.1e-9 N along (0, 0, 1), and a direct solve's rounding can leave 1.6e-9 N there`; or `node 812 is held along (0, 0, 1), and moves by 4.1e-9 mm, and a direct solve's rounding can leave 1.6e-9 mm there`. Of the known answer's two: `the solver's answer to the known movement doesn't balance what it was given`, and `the solver's answer to what it missed of the known movement doesn't balance what it was given`. It's told only once the known answer has passed, and where that's refused, the next row is | `invalid_result` | null | yes |
| The known answer missed again by over 3% (7.4): `{study}: the arithmetic can't carry this solve: asked to move the part as one piece, the solver missed some of the movement, and asked for exactly what it missed, it missed 100% of that again. Each correction leaves that share of what's wrong, and an answer is given only where it's 3% or less`; `most often this comes of two pieces of the body joined by a wall or a neck far thinner than either. The thinnest wall here is 0.00005 mm thick, near (43.052, 20, 19.44): thicken it, or take it away. If the body has no such joint, it may be a fault in Silico: report it with the deck, which export writes`. The wall is the thinnest element that has the skin on both sides, and its thickness that element's height. Where the mesh has none, as two blocks that meet at a corner: `The thinnest element here is 0.0003 mm high, near (…)`. Both are facts of the mesh, and neither says the joint is there | `invalid_result` | null; the two faces the wall lies between, where the mesh knows them | yes |
| An answer that two corrections don't settle (7.4): `{study}: the arithmetic can't carry this solve: after two corrections its answer is still changing by 3%, and Silico answers to 0.1%`; `most often this comes of a part that's thin for its length, or held loosely: thicken it, shorten what overhangs, or hold it nearer the load. If no part of it is either, or that doesn't help, it may be a fault in Silico: report it with the deck, which export writes` | `invalid_result` | null | yes |
| One that settles and still doesn't balance: `{study}: the arithmetic can't carry this solve: corrected twice, 3 components still miss by more than Silico allows for rounding`; the suggestion of the row above | `invalid_result` | null | yes |
| A singular matrix (255, and `spooles.out`); a file cut short; a value not finite, or whose square isn't; a shape whose mass isn't 1, or whose q is under 0 by more than rounding. The figure and its limit in the cause, and the suggestion that names a fault in Silico or its solver, as for a solve that misses its load | `invalid_result` | null | yes |
| A shape and its eigenvalue apart (section 9): `{study}: mode 3's shape and the solver's frequency for it don't agree: 199730 Hz by the shape, 199690 Hz by the solver`; that suggestion too | `invalid_result` | null | yes |
| More at 0 Hz than are free: `{study}: the solve found 7 motions at 0 Hz, and the fixtures leave 6 free`; `a part this thin for its length has a frequency the arithmetic can't tell from 0: thicken it or shorten it; if it isn't thin, report it with the deck, which export writes`. The cause has the least q above its rounding, and that rounding | `invalid_result` | null | yes |
| A set not proved the lowest at the most that can be asked: `{study}: 53 frequencies were found, and the solver's set is known to be the lowest only once it holds all 6 of p0000001's free motions and reaches 10 times past its shift; a mesh of 280,113 nodes can be asked for no more`. With nothing free: `{study}: 53 frequencies were found, every one under 0.503 Hz, and the solver's set is known to be the lowest only once it reaches past that; a mesh of 280,113 nodes can be asked for no more`, 0.503 Hz being √10 ÷ 2π, fixed words. For both: `set a larger mesh.size` | `invalid_input` | `mesh.size` | yes |
| Stopped by `cancel`, a newer run, the study's removal, or `close` | `cancelled` | null | no |
| A deck no request carries, or results no reply does (4.4) | `invalid_input` | `mesh.size` | yes |
| The worker or `ccx` missing, or not a program this machine runs | `worker_unavailable` | null | no |
| The directory not made, or the disk full as the deck is written | `io_failed` | null | no |
| The machine short of files or processes | `resource_exhausted` | null | no |
| More printed than is kept (4.2) | `internal`, both counts the cause | null | yes |

*Held* says whether the session answers the same inputs again with the same error, as recompute does for a step's failure. A fault of the machine's isn't held: asked again, it runs again. That includes a mesh that ran out of time, though a pattern's step that hangs is kept: a run is asked for, where a rebuild runs by itself. The `internal` rows aren't expected ever to be seen.

**10.5 Warnings.** Five codes, appended to `warning-codes.txt`, none of them `check`'s: `load_on_held_face` (`parameter` `loads.<id>.faces`, `elements` the held ones), and section 8's four, `stress_at_fixture` with `parameter` `fixtures.<id>` and the others with null. Their suggestions:

- `stress_at_corner`: `fillet it, or read the stress away from it: at a sharp inner edge the stress keeps rising as the mesh is refined`
- `stress_at_fixture`: `the stress along the edge where a held face ends keeps rising as the mesh is refined, since no real support ends so sharply: read it a little away`
- `stress_past_yield`: `a linear study's numbers don't hold past the yield strength: the real stress is lower and the movement larger`
- `movement_large`: `a linear study assumes movement small beside the part: check the load and its unit`
- `load_on_held_face`: `the load does nothing where the face is held: list faces that can move, or take the face out of the fixture`

## 11. Runs, and the results they leave

**11.1 A run belongs to its session, never to a call.** `run_study` starts one or joins the one going, and waits up to `wait_seconds`, from 0 to 600 (**W15**). A client that gives up on a call at 60 s asks again and gets the same run.

- **It waits in the session's queue for the current revision's rebuild,** as `check` does, whether or not a call still waits on it. An edit sent meanwhile waits behind it, the one place an edit waits for a run. `revision` is fixed when the run reaches the head of the queue, and is null before.
- **Then it has its model, and works out the run's key.** A kept result under that key is answered with nothing run. A run of that key going is joined. A run of the same study with other inputs is stopped, and this one takes its place. `how` says which, and is null until then. From there it goes on beside the session, off its thread, so the UI never waits (invariant 4). It asks the kernel through a client of its own, kept until it ends, so an edit's rebuild doesn't supersede what it asks.
- **A refusal found after its call has gone** is the run's end: `run` is null, and `failure` holds the rows, which are that revision's `stops`.
- **Stages:** `queued`, `rebuilding`, `meshing`, `solving`, `reading`. One run at a time in a process is past `rebuilding`, so a run can be `queued` twice: behind its session's commands, and then, its model ready and its `revision` known, behind another run. There's no percentage: 62 of the 64 seconds of a 50,000-node cube are one silent factorization. Each stage has its own clock. A study goes back from `reading` to `solving` once or twice, and once more where it's asked the known answer (7.4).
- **`solve: false` stops at the mesh,** checked and kept. It needs the body and `mesh` alone, so a study with no load can be meshed, and its node count is the one thing known of a solve's cost beforehand. A later ask with `true` carries on from it. One with `false` never cuts a solve short.
- **What stops a run:** `cancel` with the study; `cancel` naming `rebuild`, while the run waits on it; a newer run of the same study; its study leaving the document by any way; the session's `close`. **An edit doesn't.** Nor does MCP's cancellation of the call, at any stage: it ends the wait alone. That's an exception to docs/design/m4.1-command-api.md's section 6 (decisions 10 and 34), which gains: *run_study is the one exception: the run belongs to its session and not to the call, so cancelling the call ends the wait alone, whatever the run's stage, and the rebuild a run waits on is stopped only by cancel.* A finished mesh is kept.
- `status` gains `runs`, `[]` for none:

  ```json
  {"study": "y0000001", "revision": 12, "solve": true, "stage": "solving", "elapsed_ms": 48211, "stage_ms": 31020, "nodes": 21044, "elements": 12870}
  ```

  The core's waker tells a client at each stage and at the end. An MCP call with a progress token gets a notification at each stage. (Today's is sent only when a rebuild's count of steps grows, so the server and docs/design/m4.9-mcp.md change with it.) `read_logs` by the study's ID gives the mesher's and `ccx`'s own lines, at `debug`.

**11.2 The key.** A result is **current** when its key is the one the document would give now. It holds the body's rebuild key, the kernel's identity, and the platform; the study's type and `modes`; each fixture's and load's ID, type, words (`share`, `along`, `reversed`), and evaluated numbers, the faces it reaches by number, **and the direction it acts along by its bits,** a plane's as placed; the modulus, Poisson's ratio, and the density where it's used; the four sizes; the mesher's, the worker's, and `ccx`'s identities, their programs' own bytes hashed; and the versions of the core's mending, deck, stress, and entry rules. **It doesn't hold** a name, a note, the study's ID, the material's ID, or the yield strength. The direction has to be there: a plane a force is along needn't be one the body is built from, so moving it changes nothing else in the key. A mirror's and a draft's step keys hold their plane's place for the same reason. A mesh has a key of its own, with no fixture, load, or material in it, so changing a load meshes nothing.

A new `ccx` or mesh worker therefore leaves every result outdated, with its numbers still shown: a result marked current has to be the one a run now would give.

**11.3 Where they're kept.** In `.silico-cache/studies/`, **never committed** (invariant 6), sealed with the user's secret as a step's result is, under a bound of their own of 2 GiB (`study_result_bytes`), so a rebuild's cheap entries can't push out a result that took minutes. The least recently used goes first, but a study's latest goes last.

- An entry holds all a read needs: the skin, with the movement, the averaged stress tensor, and the elements' least and greatest at each of its nodes; the highest stress and the greatest movement with their places, which can be inside; every node's force; the document's text as it was run, the key of each step the run read, and the four builds' identities. The last two are what `changed` and `builds` are worked out from, since a key can't be read back.
- A study's latest result is found by the document's file name and the study's ID, so an outdated one is still there when the file is opened again. A renamed file loses only those.
- In memory instead, under the same bound and order: an untitled document's, until its first save; and any document's where the cache keeps nothing (no secret, or a cache directory that's a link or leads out of the workspace). `cache_clear` removes none: they aren't the rebuild's.
- On another machine, or once the cache is deleted, a study reads as never run: `none`. Nothing in the file says otherwise.

**11.4 Outdated.** An old result stays, apart, and says why (U5). In the `study` read `result` holds a current result or null; an old one is under `outdated`, beside what changed. A client that knows only `result` can't read a stale number as good.

`changed` is `diff`'s answer between the text as run and the text now, in `diff`'s own shape (`parameters`, `materials`, `changes`), less what can't have moved the key: names, notes, other studies, a feature the run didn't read or one whose own result is the same, and an expression respelt to the same value. What the run read is every feature the body is built from, every plane a load names, and what each of those is placed from. `builds` lists which of `kernel`, `mesher`, `solver`, and `silico` changed. If the keys agree the result is current, whatever the texts say, so an undo makes it current with nothing run.

## 12. Commands and tools

Each is a command of the core first, then MCP's tool, the CLI's, and the app's (invariant 3).

**12.1 `study`** reads one, from the current model or the published, asking no worker: `{"session": "s1", "model": "current", "study": "y0000001", "points": [], "about": null}`. For the example, after a run. The loads, areas, and reactions are by hand; the stress, the movement, and the mesh's counts are made up:

```json
{
  "id": "y0000001", "type": "static", "name": "Bracket under load",
  "body": {"start": "p0000001", "feature": "f0000001", "material": "a6082t05", "material_from": "part"},
  "fixtures": [
    {"id": "00000001", "type": "fixed", "name": "Fixed 1", "faces": [{"face": "p0000001.pad.Face(G s0000001.sketch.Edge.e0000006)", "also": [], "area": 1952.483411}]}
  ],
  "loads": [
    {"id": "00000002", "type": "force", "name": "Force 1", "faces": [{"face": "p0000001.pad.Face(G s0000001.sketch.Edge.e0000003)", "also": [], "area": 1952.483411, "force": [0, 0, -500]}], "resultant": [0, 0, -500]}
  ],
  "resultant": [0, 0, -500],
  "stops": [], "stops_total": 0,
  "warnings": [], "warnings_total": 0,
  "free_motions": [],
  "safety_factor_problem": null,
  "mesh": {"size": 2.747466, "least": 0.549493, "per_turn": 12, "growth": 0.3, "nodes": 21044, "elements": 12870, "straightened": {"elements": 0, "farthest": 0, "faces": [], "faces_total": 0}},
  "run": null,
  "failure": null,
  "result_state": "current",
  "result": {
    "stress": {"highest": 88.1042, "at": [9.564221, 20.102088, 5.019027], "face": "f0000001.fillet.Face(G …)", "edge": null, "lowest_element": 86.9213, "highest_element": 89.6044},
    "movement": {"highest": 0.319204, "at": [60, 40, 0], "face": "p0000001.pad.Face(…)", "edge": "…", "vector": [0.011, 0.0004, -0.319014]},
    "safety_factor": {"least": 2.95105, "limit": 260, "limit_from": "yield_strength", "stress": "von_mises", "at": [9.564221, 20.102088, 5.019027], "face": "f0000001.fillet.Face(G …)", "edge": null},
    "reactions": {
      "about": [0, 0, 0],
      "rows": [
        {"load": "00000002", "fixture": null, "shares_with": [], "force": [0, 0, -500], "moment": [-10, 17.4392, 0]},
        {"load": null, "fixture": "00000001", "shares_with": [], "force": [-0.0000000021, 0.0000000009, 500], "moment": [10, -17.4392, 0.00000000004]}
      ],
      "unbalanced": {"force": [-0.0000000021, 0.0000000009, 0.0000000032], "moment": [0.0000000001, 0.0000000002, 0.00000000004]}
    },
    "rigid": null,
    "modes": null,
    "points": [],
    "solves": 2, "last_correction": 0.0000000000004,
    "warnings": [], "warnings_total": 0
  },
  "outdated": null
}
```

- **`also`** holds the other names the study stores that find the same face (2.1).
- **`mesh`** has its four sizes as soon as the body is built, and its counts once a mesh of these inputs is kept, null until then. `run_study` gives the same object.
- **A load's `resultant`** is exact before any run, but for a pressure on a curved face: that needs the mesh, so it's null until a result has it. `total` on faces that aren't parallel shows its shares adding to `force` and their vector sum less.
- **Moments are in N·m,** as the document writes a torque.
- **`shares_with`** has the IDs, in the study's order, of the fixtures a fixture shares a node with where the split between them is Silico's and not statics', so only their rows' sum doesn't depend on the mesh (7.5). Square rollers that meet aren't in it. A load's is always empty.
- **`solves` and `last_correction`** say how the answer was come to (7.4): how many times the study was solved, 2 or 3, or 1 where its first answer missed nothing and 0 where every node is held; and how much the last correction changed it, as a share. The app shows them in the run's details. No warning is made of either.
- **`result` has no revision.** It outlives its session on disk, and two studies of one key share it, so a session's revision number would name another document.
- **`run`** is the study's entry of `status.runs`, less `study`. **`failure`** is the last run's errors while the inputs are still the ones that failed: `{"revision": 12, "errors": [], "total": 1}`.
- **`points`** are up to `study_points`, 100. Each is answered as `{"asked": [20, 0, 5], "at": [20, 0, 5], "distance": 0, "face": "…", "stress": 47.9012, "movement": [0.0031, 0.0002, -0.0713]}`. With no result there's nothing to read, so a request with any is refused, `invalid_input` on `points`: `y0000001 has no result to read points from`; `run_study makes one`.
- **One object for both types,** so every key is always there: a frequency study has `loads`, `resultant`, `safety_factor_problem`, `stress`, `movement`, `safety_factor`, `reactions`, and `points` null, and `rigid`, as `free_motions`, and `modes`: `[{"mode": 1, "frequency": 1288.95, "near": []}]`.
- **`study: null`** lists every study: `{"studies": [{"id": "y0000001", "type": "static", "name": "Bracket under load", "stops_total": 0, "warnings_total": 0, "run": null, "result_state": "current", "result": {"highest": 88.1042}, "outdated": null}]}`, an old result's under `outdated` in the same way. A frequency study's `highest` is null.

An old result, by the key of 11.4:

```json
"result_state": "outdated",
"result": null,
"outdated": {
  "changed": {
    "parameters": [], "materials": [],
    "changes": [{"feature": "y0000001", "name": "Bracket under load", "field": "loads.00000002.force", "before": 500, "after": 800}],
    "builds": [], "total": 1
  },
  "result": {}
}
```

**12.2 `run_study`:** `{"session": "s1", "study": "y0000001", "solve": true, "wait_seconds": 45}`.

```json
{"study": "y0000001", "revision": 12, "state": "running", "how": "started", "run": {"revision": 12, "solve": true, "stage": "solving", "elapsed_ms": 45003, "stage_ms": 30110, "nodes": 21044, "elements": 12870}, "mesh": {}, "result": null}
```

`state` is `running` or `done`; `how` is `started`, `joined`, or `kept`; `mesh` and `result` are the read's own objects (`{}` stands for one here), by the same code. A wait that ends before the run has its model answers what's known: `how` and `mesh` null, `stage` `queued` or `rebuilding`, and `revision` null while it's `queued` behind other commands. `result` is null with `solve: false`. A study that can't run, a run that failed, and one that was stopped are refusals, by section 10.

**12.3 The edits.** `add_study` (`revision`, `study`) adds one whole, as the document writes it, and `study_add` (`revision`, `study`, `fixtures`, `loads`, each `[]` for none) adds into one, by one rule of names: `add_<thing>` makes, `<thing>_add` adds into. IDs, names, `v`, `fixtures`, `loads`, `mesh`, `modes`, and an `acceleration` are filled where left out. The answers are `{"study": {}, "index": 0, "filled": ["id", "name", "mesh"], "read": {}, "changed": true, "commit": null}`, the study as the document now writes it and its place among the studies, and `{"study": "y0000001", "added": ["00000003"], "read": {}, "changed": true, "commit": null}`, as `sketch_add` gives its own. A copy is a read and an add with the study's own ID left out. **Both answer `read`,** the study as `study` reads it at the edit's revision, so an agent sees at once that the part can still slide. That waits for the model, as `add_feature` does for a face sketch's `default_x`, and neither is refused for what the read finds.

**12.4 Views.** `study_shape` (`model`, `study`, `value`: `stress`, `movement`, `safety_factor`, or null; `held`) gives the skin's triangles, each run a named face, with the movement and one value at each node, packed as `meshes` packs, with `held`. Beside `meshes`' own keys it has `result_state`, `value`, and `range`, the least and greatest shown. `render` gains `study`, `{"study": "y0000001", "value": "stress", "scale": null}` or null: the body coloured by one result and bent by a scale, null for automatic, at a tenth of the body's longest side. Its answer gains `study`: `{"study", "result_state", "value", "range", "scale"}`. Both put `result_state` first, and an outdated picture is drawn dimmed, never in full colour.

**12.5 `export`** gains `format` `inp`: `features` the study's one ID, `tolerance` null. It writes the deck a run of the current revision would solve, a frequency study's as it's first asked, never starts a mesh, and refuses a study with none, `invalid_input` on `features.0`: `y0000001 has no mesh of its present inputs to write a deck from`; `run_study with solve false makes one`. Its answer gains `deck`, null for the other formats:

```json
"deck": {"study": "y0000001", "nodes": 21044, "elements": 12870, "sets": [{"set": "H1", "fixture": "00000001", "load": null, "nodes": 412}, {"set": "L1", "fixture": null, "load": "00000002", "nodes": 233}]}
```

**12.6 The reads there are.**

- **`outline`** lists the studies after the joints, each fixture and load on a line and each of its faces on a line below it, so that one face's edit is one line of `git diff`. An expression is beside its value. An automatic size is `automatic (2.747466)`, from the **stored** fingerprint of the body's last feature, since an outline is made from the text alone, and `automatic (?)` where there's none.

  ```
  studies
    y0000001 "Bracket under load" static p0000001, mesh automatic (2.747466)
      00000001 "Fixed 1" fixed
        p0000001.pad.Face(G s0000001.sketch.Edge.e0000006)
      00000002 "Force 1" force 500 each, along normal
        p0000001.pad.Face(G s0000001.sketch.Edge.e0000003)
  ```
- **`diff`** gains no list. A study's changes are in `changes` after the features' and the joints', by its ID and `set_field`'s path. One added or removed has `field` null and its place among the studies, from 0, as a feature has its place in the timeline. `remove_feature`'s `index` is the same place.
- `check` lists a study's problems and never runs one. `text`, `undo`, and `redo` carry the block. `timeline` lists no study.
- **The undo steps** are *Add study Bracket under load*, *Add Force 2 to Bracket under load*, *Set Force 1's force*, *Remove Force 2 from Bracket under load*, and *Remove study Bracket under load*.

`cancel` gains `study`, required with `run_study` and refused with anything else. It may be left out of a request, which then means what it meant (docs/design/m4.1-command-api.md, section 8). It answers `{"command": "run_study", "study": "y0000001", "stopped": true}`, and `study` is null in its other answers.

**`version`'s limits** gain `studies`, `study_members`, `study_faces`, `study_modes`, `study_mode_nodes`, `study_nodes`, `study_points` (100), `study_result_bytes` (2 GiB), `mesh_seconds`, `solve_seconds`, `solve_memory_share` (0.5), and `wait_seconds`. A share and not bytes: `version` is the same on every machine, and a test holds it to its example. The bytes are in a run's error. What `study` and `status` answer of runs and results depends on what this machine has kept, so docs/design/m4.1-command-api.md's section 10 lists them with what else isn't a function of the document.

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
- **The schemas' own references** cost what they cost where they're used: `cancel`'s has no `FeatureId` to point at, 205 bytes more than counted. `remove_feature`'s description is 1,002 characters of its 1,024, so it's shortened before it gains a sentence, as the materials design says too.
- **Once** M7.5's tools and the first trim have merged (#774, #828): the list is 171,186 bytes of a ceiling of 172,000 ([m4.9-mcp.md](m4.9-mcp.md), *Size*), so this raises the ceiling by its own bytes, to 180,000 at most without the maintainer.

**12.8 The CLI.** `silico study [--study=ID] [--json] FILE...` runs each study, or the one named, and prints its numbers. A kept current result is printed as `kept`, with nothing run. Exit 0: every study gave a result, warnings or not, since Silico gives no verdict. Exit 1: a study can't run, or failed for the document's reasons. Exit 2: it couldn't be run (usage, a missing worker, a crash, a time limit, memory). `--json` gives a line a study. A file with no studies is exit 0, saying so on stderr.

## 13. Where this differs from FreeCAD 1.1.3

The behaviour ported is the port note's. Each difference has its reason there or above.

| | FreeCAD | Silico | |
|---|---|---|---|
| A force on a face that's curved, or has a curved edge | off by its mesh's area over the true one: short on a cylinder, and 500.139 N on the bracket's base for its two holes | its share exactly | 2.1 |
| A pressure on a curved face | `*DLOAD`, which `ccx` sums at three points of a facet: von Mises off by 0.1% on 16.1's cylinder | six points, exact | 2.2 |
| Gravity on a body with a curved face | by the mesh's volume: 0.99984 of a round bar's weight, at 12 elements a turn | the body's own mass | 2.2 |
| A flat face that's a B-spline, as a ruled loft's can be | has a normal | isn't a plane, to a roller or a `normal` force, as it isn't to a sketch | 10.2 |
| A force left at its default | pulls, along the first face's outward normal | `normal` pushes, into each face | 1.4 |
| A force's direction | the first face's normal, if none is given | always given; `normal` only on flat faces, each its own | question 9 |
| Holding a face in one axis, or moving it by an amount | `ConstraintDisplacement` | not yet: a fixed face and a roller hold a flat-faced part every way a static study needs. A curved face held in one axis, and a movement given, come as a fixture type of their own | question 11 |
| Principal stresses, the greatest shear | worked out at each node | not yet: the safety factor needs von Mises alone. The skin's tensors are kept for `points`, so a read of them can come later with nothing run again | question 15 |
| Faces to nodes | by distance; one that finds none is written empty | by the mesher's numbers; a face with no facet fails the mesh | 4.1 |
| Loads a frequency study can't use | dropped without a word | refused | 1.6 |
| A frequency's limits | 0 and 10⁶ Hz, which leaves out eigenvalues under 0 | the count alone | 6 |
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
- **A facet belongs to a face of the shape that was meshed,** which is the body today. A ring round a screw will be a part of a face, so a facet may later belong to a part of a named face, and no read may assume otherwise.
- **Two bodies that only touch are meshed in a request each.** Given both at once, Netgen refines the clearance between them: 54,389 nodes against 10,681 (measured, run 51671814253). A shared face with one set of nodes, which a bonded pair may want, needs both in one, so a request takes a list and a facet says its body.
- **A `body` in a result is always a feature's ID.** A screw, which is no body, will get a key beside it.
- **`static` doesn't mean linear,** or one solve. Contact is neither.
- **The stress's source belongs to the study's kind.** Section 7.1 holds while the material is linear and strains are small. Plasticity needs `ccx`'s own stresses, and a contact face's nodes balance in pairs. The key holds the rule's version, so either can come.
- **In an assembly** an element needs an instance beside it, and these are bare strings. A study there will need a new `v` of the type, as it would whatever their form (section 19).

## 15. Determinism

**The solver: built from source by the recipe's compilers and flags, on one thread, on each platform's own math library, it gives the same bytes on Linux x86-64 and macOS ARM.** Every movement, stress, and force as doubles of 42 generated static studies, and the eigenvalues, shapes, and matrices of 12 frequency studies, 125 to 2,535 nodes, are alike, run after run, and alike with the `libm` shim linked in and without it (run 51704458497). That's 54 studies on regular meshes a script made, none of a real part from the mesher: strong evidence, and no proof (**W4**). conda-forge's package, the same program built otherwise, differs between the two by up to 1.3 × 10⁻¹¹ of the greatest stress.

**Why the platform's math reaches no answer.** The shim isn't linked into `ccx` (section 4). In its place stands a fact about the solve, which a test holds: a solve that calls no inexact math function can't differ by one.

- **A static study's solve calls none, and a frequency study's takes two values:** atan(1), for π, and ARPACK's 2⁻⁵³ to the double nearest 2/3, under which an eigenvalue counts as 0. Each is the double nearest the true value, `0x1.921fb54442d18p-1` and `0x1.965fea53d6e46p-36`; the true values lie 0.28 and 0.23 of a unit in the last place from them, so a library gives another only if it errs by over 0.72 of one. `tests/simulation/math_calls.py` solves a deck of every kind the core writes, on Linux, and fails on a call from any other routine, naming it; and it holds both platforms' libraries to the two values.
- **`ccx`'s import check** holds, on both platforms, that it asks the platform for no inexact function outside a fixed list (`third_party/calculix/build.sh`), and none of glibc's vector ones.
- **Nothing is read that the platform's math does reach:** `ccx`'s own estimate of its error, which agreed between the platforms in 10 of the 42 studies, and the digits of a time in its results file's headings. The deck asks for `U` alone (7.1), so the estimate isn't worked out.
- **A kind of study whose solve calls more isn't offered inside invariant 5 on this build.** Its deck goes through `math_calls.py` before it's offered. A call with one argument whatever is solved may join the known ones, with its value by hand. For any other, the choice is the maintainer's: the shim linked into `ccx`, with his grant of its file under a licence the GPL's version 2 takes, which changes no stored bit of a static or frequency study (the 54 are alike with it and without); or that kind outside invariant 5, by (b)'s sentence. A call is never argued to decide little: glibc picks its code for these functions by the processor.

**The mesh:** the same bytes on both under the recipe, on one thread, for all 316 shapes that both meshed from the same size, and from run to run with other meshes beside it (run 51726020340, **W16**). One shape's sizes were a last bit apart, by each platform's own `pow`, and its meshes differed: the automatic size has to come from `libm` and be rounded, as 1.5 has it.

Everything a result holds is the core's own arithmetic on one array from `ccx`. So if `U` is the same to the bit on both, the whole result is.

**Where it isn't, a verdict can differ too,** as by any limit. A study is given or refused by whether its last correction is over 0.1%, and past a `long` of 10,000 by whether the solver misses over 3% again of what it missed of the known answer (7.4). Both are rounding's, so they come out otherwise wherever a bit of `U` does. Of 815 thin bodies, 107 had one within a factor of two of that. So no test or case rests on a correction, or on a known answer, within a factor of five of its line.

**How many solves a study takes can differ as well,** near the line, by the order its nodes are numbered in, and so wherever a platform's bits differ. A strip 500 × 10 × 0.2 is changed by 0.081% by its first correction with its nodes in one order, and given; in another it's changed by 0.76%, and by 0.005% by a second. The answer that's given keeps to 0.1% either way: what's left of rounding in it is next to nothing.

**For Trevin:**

- **(a) Both inside invariant 5.** What it takes:
  - `tests/determinism/study-reference.json` holds the bits of the mesh and of `U` over some dozens of generated studies, checked on both platforms, and the invariant's list of references gains its name.
  - **gfortran 15.3.0 and its runtime in the recipe,** pinned, with `-ffp-contract=off` and its vectorizer off, which calls glibc's vector math. It has no Fortran compiler today.
  - **The recipe's fourth rule names `ccx` as outside it,** since `ccx` links no shim, and says what holds in its place, the four points above. The words proposed are in the pull request that builds it, SIM.1's.
  - **Its seventh rule,** that a worker whose output is a result asserts its floating-point traps are off, can't be kept by a program that isn't a worker. It's held from outside instead (section 4.2).
  - **Every platform added later has to give `ccx`'s bits too,** and its math library the two values, Windows among them.
- **(b) The mesh inside, the solve outside,** with a sentence like the render worker's: *a study's solve is outside this: nothing the solver returns goes into a document, a name, a key, or a value compared by bytes.*

Under (b) the four points bind nothing. They're kept until he answers, so that a yes takes nothing back.

**The recommendation is (a),** for static and frequency studies. Contact stays outside it. One bolted joint in contact gave the same bytes on both platforms on this build, with the shim and without (its text results and all 30,669 records of its restart file, run 51704458497), where the package's had moved a stress by 10⁻⁵. But its solve calls the platform's math with arguments that change with the study (a power of a contact face's count of points, in `bsort_`; a logarithm in `checkconvergence.c`, which 13 of CalculiX's own decks reach), so by the fourth point it's for its own design and the maintainer. The mesher chosen repeats (W16).

**The design obeys (b)'s sentence whichever he takes,** so nothing built before his answer has to change: results never enter the document, a key holds the inputs and the programs and never an answer, and expected values are compared within a stated bound.

## 16. Tests

Every expected value is from outside the code: a hand calculation, a published benchmark, or FreeCAD. Each case says its **kind,** which says how it's judged, and its bound (**W18**):

| Kind | Judged |
|---|---|
| Exact on any mesh | One mesh, within ten times the worst miss a sound solve of it shows |
| Smooth, with an exact answer | The default size and half of it: the finer within the case's bound, **and its error at most half the coarser's,** unless the coarser is already within ten times the case's *floor*, the error of the reference itself or of the digits read. One mesh in a loose bound can pass with a load 0.3% out |
| Published, or a theory's | One mesh, within the source's own error and the mesh's, as the case states them |
| Singular | The default size and half of it: it **rises** by at least 10%, and the warning says so |

**16.1 By hand, through the real workers:**

| Case | Expected | Kind |
|---|---|---|
| A bar 100 × 10 × 10, E 210,000, ν 0.3, its end and two sides that meet on rollers; pulled by 10,000 N, then by 100 MPa | 100 MPa everywhere, +; 0.0476190 mm along the pull; each free side in by 0.00142857 mm; so 0.0476619 mm in all at the far corner, the greatest movement a result shows. With a yield of 250, a safety factor of 2.5; set to 200 with nothing run, 2, and the result still `current` | exact |
| The same at ν 0.49, then −0.3 | 100 MPa; each free side in by 0.00233333 mm, then out by 0.00142857 | exact |
| The same at ν 0 and 8,000 kg/m³, 125,000 m/s² along it | 100 − x MPa; 100 at the held end; 0.0238095 mm; reaction 10,000 N | exact |
| The first, turned 30° about (1, 2, 2) ÷ 3, so that every normal has three components | the same, by rollers at a slant; reaction by statics | exact |
| A stepped block, no two faces alike, fixed on one; each load kind on each other face in turn; a force in each of `along`'s forms (`normal`, an axis, a named face, a plane, a plane itself `reversed`), each with the load's `reversed` false and true; then `each` and `total` on two, a pressure beside the held face, and gravity | the reaction's force **and moment about a stated point,** by statics. `normal` on a face and `along` that same face come out opposite | exact |
| The same block under six loads at once: a force, a pressure, two forces that push it no way between them and turn it, since no load is a moment, and two gravities | the reaction's force and moment, by statics: a load lost, counted twice, or turned round moves its force by 300 N at least | exact |
| `total` over a cylinder's side and a flat face | each one's share, by areas worked by hand, and the reaction's force. Its moment converges with the mesh (2.1) | exact; the moment, smooth |
| The bar under gravity across it, fixed at one end, 7,850 kg/m³ and 9.80665 m/s², ν 0.3 | a reaction of 0.769822 N, and its moment | exact |
| A cantilever 100 × 10 × 10, 1,000 N, E 210,000, ν 0 | 1.91619 mm down at the middle of its end face, bending and shear, within 0.02%: a beam's answer, which the solid settles 0.004% under. The end turns too, so its greatest movement, 1.92151 mm, is on that face's top edge or its bottom one, which tie | theory |
| The same, one depth from the root | 540 MPa, floor 0.001%: the solid is 0.0008% under it | smooth |
| The same at ν 0.3, the stress at its held edge | no value: `stress_at_fixture`. At the edge's middle its rise nears 22% as the mesh is refined, from below; over the whole held face, on a mesh in rows, it was 21% from twice the default size to it, and 27% from it to half | singular |
| A thick cylinder, radii 30 and 50, 20 long, 1 MPa inside, E 210,000, ν 0.3, as a quarter on three rollers, one end free | at the bore: hoop stress 2.125 MPa, von Mises 2.76417, and 3.46429 × 10⁻⁴ mm outward, floor 0.0005%, the digits': the answer is the solid's own. Its highest stress is on the bore's face, at r = 30 | smooth |
| A stress with three distinct shears, from movements set by hand | each in its own place | exact |
| Bending on two elements, by hand | each corner its own | exact |
| NAFEMS LE10, its deck, solve, and stress alone, since no study can hold a curved face along x and y, or a line. Until the mesher's client is in, on a mesh made in rows, which needs no solid. The mesher needs one: a B-rep FreeCAD makes, no kernel request of Silico's drawing an ellipse, its outer face split at half its height so that the line it's held along is an edge | −5.38 MPa, within 1%: this mesh's own miss, 0.68%, rounded up. A line can't hold a solid, and gives more the finer the mesh is beside it, so −5.38 is one mesh's figure, no mesh gets near the stress's limit, and another mesh needs a bound of its own. Solving it again for what it misses (7.4) moves what's read in its twelfth digit | published |

**What rounding does to a thin part** (7.4): each held at one end and pushed down at the other: a block 60 × 40 × 30; strips 300 × 20 × 1 and 300 × 12 × 0.3; the first strip moved to (1,000, 1,000, 1,000); a bar held all round for most of its length; and a plate 200 × 200 × 4 at 2 mm, over 200,000 nodes, since a block of so many would need more memory than half a hosted runner's: all given, each reaction by statics. And three of the ways a study ends:

| Case | Expected | Kind |
|---|---|---|
| A strip 300 × 12 × 0.3, ν 0, 0.01 N: corrected once | −15.8730 mm at the end's middle, −F L³ ÷ (3 E I) − 6 F L ÷ (5 G A), within 10⁻⁵: at ν 0 the held end resists nothing a beam's formula leaves out, so what's left is the mesh's own error, h² ÷ (4 L²), 8.2 × 10⁻⁶. As first solved it's some 5 × 10⁻⁵ off | theory |
| A strip 50 × 30 × 0.02 out of the side of a block 100 × 100 × 60, the block held by its base, 0.001 N on the strip's end: corrected twice, by 1.1% and by 0.011% | given, its reaction by statics. In the first answer the block's forces miss by nine times what may be given, which is rounding and no fault | exact |
| A strip 500 × 10 × 0.05, 10⁻⁵ N | refused: its answer is still changing by 59% after two corrections | refused |

For frequencies, a bar 1,000 long with a section 10 × 10, and others. The bar's bending modes would come first (8.33 Hz, 52.2, and on), so rollers on its sides take them away:

| Case | Expected | Kind |
|---|---|---|
| The bar, E 210,000, 7,900 kg/m³, ν 0, one end and two sides that meet on rollers | 1,288.95, 3,866.85, 6,444.75 Hz: odd multiples of the first, within 10⁻⁶ | exact, to the digits shown |
| The same, on the two sides alone | one `rigid`, along the bar; 2,577.90, 5,155.80, 7,733.70 Hz | the same |
| A block nothing holds | six `rigid`, each named, and `modes` above them | a count, exact |
| A bar 100 × 10 × 10, 7,850 kg/m³, ν 0.3, nothing holding it | 5,134.9 and 13,356.8 Hz, each twice, Timoshenko's, within 1% | theory |
| A free strip 1,000 × 10 × 1, E 210,000, 7,850 kg/m³, ν 0.3, one mode asked for | 5.3166 Hz, within 1%: thin, and free | theory |
| **A rubber strip** 400 × 20 × 1, 1 MPa and 1,100 kg/m³, ν 0 so that a beam's formula is the solid's, held at one end, one mode asked for | 0.03044 Hz, within 1%, and never its second, 0.1908: `ccx` finds the modes nearest 0.16 Hz (section 9) | theory |
| A cantilever 100 × 10 × 10, 7,850 kg/m³, ν 0.3, fixed | 828.94 Hz, Timoshenko's, within 1%; modes 1 and 2 a pair, each in the other's `near` | theory |

**Where they run.** With the real `ccx`, in the CalculiX lane (.github/workflows/calculix.yml), on Linux and macOS, for a pull request or a push to main that changes what they rest on: the road, the simulation worker, `ccx`'s recipe, and the kernel that builds and describes their bodies. The gate has no `ccx`, and leaves them out, until SIM.9 makes that lane required or the gate builds one. The oracle runs where the other oracles do. **None runs once for every mutant.** A hosted Mac has 7 GB, so the large mesh is Linux's alone. The reference file (section 15), once there's one, is the determinism lane's, whose path filters then gain the new crate, `ccx`'s recipe, and `tests/simulation/`.

**16.2 FreeCAD as the oracle,** on **Silico's own mesh** given to headless FreeCAD 1.1.3, so the mesh isn't what's compared. FreeCAD puts its own constraints on the same faces and writes its own deck. First the two decks are compared as what they mean: the held nodes and directions as sets; each node's load, FreeCAD's `*DLOAD` rows turned into nodal forces by the harness; the material's numbers. Then the answers, to 2 × 10⁻⁵ of the largest value on flat faces with straight edges: FreeCAD's rounded constants are off by up to 10⁻⁵ at a corner, and its six-digit file by 5 × 10⁻⁶ more. **FreeCAD's deck is solved by conda-forge's `ccx`,** a build that isn't Silico's. The oracle's environment has none today, so `pixi.lock` gains it.

- **The cases** are FreeCAD's own solids that carry over: `box_static`, `ccx_cantilever_faceload`, and `constraint_selfweight_cantilever` with its end faces fixed, beside Silico's. `box_frequency` isn't one (the port note, 7.2). For frequencies the harness puts both of FreeCAD's limits at 0.
- The harness gives FreeCAD the skin's triangles, without which its force takes an older road that drops elements; uses only meshes with nothing straightened, since FreeCAD finds nodes by distance; and maps each load to the FreeCAD object that means the same, written in the case. Gravity's cases have flat faces, where the mesh's volume is the body's.
- **Listed as differences,** four, each with both answers and which is right by hand: a force on a face that's curved or has a curved edge; a pressure on a curved face; a force left at its default, which pulls; and a fixture whose faces find no nodes (section 13).
- **Never compared,** since FreeCAD has none: reactions, the balance, the free motions, the safety factor, a roller at a slant.
- That headless FreeCAD takes a mesh node by node with its skin is read from its source, not run.

**16.3 With no solver, on every pull request:**

- The format: read, written, gated, edited, undone, removed; a body's start removed and put back, byte for byte; each refusal's words. Each limit at its value and one past it.
- **What holds a node and a body:** nothing held; rollers one way, two, and three; a slant; one roller on 1,000 coplanar faces along (0.3, 0.4, 0.5), free along its plane; two faces in one plane whose normals differ in the last bit, and by 10⁻⁹ rad, one direction; a pair each side of 10⁻⁶; three within 2 × 10⁻⁶ in both orders, so that the order's effect is pinned.
- The deck: golden decks byte for byte, the first ones worked by hand; numbers at 20 and 21 characters; a set of 17 nodes; no name, time, or ID in it.
- **Loads on nodes, before they're scaled,** since a scaled force sums to its share whatever its weights are: a flat face's weights sum to its area; a cylinder's, at 12 elements a turn, to 0.9999 of it; the elements' volume to the body's. A flat straight-sided facet's corners 0 and midnodes a third, to rounding; one with a curved side, by hand. A facet handed over in the wrong order still pushes in. FreeCAD's node orders (`test_mesh.py`).
- The mesh's checks and mending, on elements made by hand; the fake mesher answers the four sizes it was sent.
- The reader: recorded files, then each cut short at every record, a value not finite, a node missing or moved by a bit, a warning.
- **Each row of 10.2 to 10.4,** with the case just the other side of its line where it has one. `ccx`'s endings in pairs: 255 with `ALLOCATE failure` and with `spooles.out`; 16; a kill nobody sent and a crash of its own. And the *held* column: a refusal answered again with nothing run, a fault run again.
- **Each warning in a pair,** on stored vectors: 0.9° and 1.1° of an inner edge; 90° and 92° beside a roller; an edge between two fixed faces, and between two rollers, silent; a factor of exactly 1 silent and 0.99999 warned; a movement of 9.99 mm on the 100 mm bar silent and 10.01 warned; a load on a held face, in each of its ways.
- `points`: one facet with six unlike values, asked off its centre, by hand.
- **Frequencies on stored vectors:** one table for each of section 9's checks missed, a set that isn't proved and the ask after it, the scaled density's text, a shape's scale, its sign and its ties, and `near`.
- Runs, waiting, cancelling, staleness, and every command's envelope, **on a fake mesher and a fake solver that replay the recordings,** as the fake kernel serves the core's tests now. The simulation worker's own tests run a small program of Silico's in place of `ccx`: one that prints its environment, one that sleeps, one that keeps taking memory, one that leaves its file unfinished, one that ignores a closed pipe.
- **A solver that lies.** `ccx` finishes and is wrong in the solver study's section 4 for these, and each stops here:

  | What's wrong | Stopped by |
  |---|---|
  | A body nothing holds, or that can turn, balanced loads or not | 2.4, before the run |
  | A folded element | 5.2, straightened: the right answer, and `straightened` says so |
  | A number of 21 characters | 6, never written |
  | A card misspelled or skipped | 7.2, its warning |
  | A value not finite; a file with no end mark, or no results | 7.2 |
  | A load or a modulus that isn't the core's, on a stout part, in one deck or in all | 7.4, a fault |
  | A load left out of a study's first deck, smaller than a direct solve can leave there | 7.4, put right by the second solve; the tests see it, by what the first answer missed |

  Two of a brick's corners in one place is a deck the core can't write.

**16.4 The done test,** as M4.9's bracket: a recorded MCP session that CI runs from its `spec.md`, and a live run by a fresh agent given only `silico serve`.

> Hold the bracket by its back and push 500 N down on its base. Say how hard it's stressed and where, and make it better if a sharp corner is what's wrong.

It starts with the inside corner sharp, and:

1. holds the back by a roller; is told two slides and a turn are free; fixes it instead;
2. runs, and is told by `stress_at_corner`, with the edge's name;
3. fillets that edge by that name; reads the old result as `outdated`, the fillet named as what changed;
4. runs again: no such warning. The reactions are equal and opposite to the load both times, and their moment about the origin follows the edit: 10 and −16.1672 N·m with the corner sharp, whose flat top starts at x = 5, then 10 and −17.4392, where it starts at 10;
5. reads the stress on the base's top at its free side, (20, 0, 5), 40 mm in from the free end and 10 mm from the fillet's toe: **47.7 MPa by hand, within 5%.** (500 N spread over 1,952.483 mm², the holes' area left out, has a moment of 7,951 N·mm there, on a section of 40 × 5: 6M ÷ bt².) The side is free, so the stress is along x alone and von Mises' is the same. Halfway across, at y = 20, the wide base can't curl, and a right answer reads 43 MPa.

**How the recording is compared:** as M4.9's is, reply by reply as text, under 15(a). Under 15(b) each number the solver decides is compared within its bound, and the rest as text: a force that should be 0 is noise in every digit, and would differ first.

The prototype's 88 MPa at the fillet is no expected value: its rise is a made-up curve.

**16.5 For frequencies,** the same bracket: a study from the static one's fixtures, its first mode read, and a `loads` refused in 10.1's words.

## 17. Protected changes

Listed, and **not made** here. Each lands with its step, approved there.

1. `document-schema.json`: `studies`, and `Acceleration`.
2. `error-codes.txt`: `mesh_failed`. `warning-codes.txt`: the five. `invalid_result`'s description.
3. `commands/`: the new `add_study`, `study_add`, `study`, `run_study`, and `study_shape`, with examples; `status` (`runs`), `cancel`, `version`, `export`, `render`, `read_logs` (a study's lines), `set_field` (a study's fields); `remove_feature` (`broken`, and `rewired`'s field), `suppress_feature` (`broken`), `move_feature` (`rewired`'s field), `outline`, `diff`, `check`; and, where a study's text is read, `parameters` (`readers`), `rename_parameter`, `remove_parameter`, and the sketch edits that list the names they touch.
4. `tools.json`: the five tools and the widened words; `crates/silico-cli/tests/contract/study-line.json`, new.
5. `tests/golden/studies.silico`, a document with studies; `tests/golden/simulation/<case>/`, each with its mesh, its deck, and **what `ccx` gave for it,** so a deck can't change without its recording made again; and `cases.json`, with every value by hand, its formula, its kind, **and its bound,** since a bound widened to pass is the cheapest way to go green.
6. `tests/oracle/studies/`, documents and `cases.json`, as `tests/oracle/measures/` is; and conda-forge's `calculix` in `pixi.lock`'s oracle environment, no protected file but the oracle's own solver.
7. `tests/determinism/study-reference.json`: bits, or values and their bounds, as invariant 5 is answered; and its name in the lists of protected files, CLAUDE.md's and ARCHITECTURE.md's.
8. **ARCHITECTURE.md,** the maintainer's to agree: invariants 1, 2, 5, 6, 7, and 8, in the words the opening and section 15 give; and what follows from them in *Process model* (two workers, and a program under one), *Crates*, *Document model*, *License* (CalculiX, SPOOLES, ARPACK, the mesher), *Scope*, and the recipe (gfortran and its runtime, and its fourth rule's words for `ccx`).

Designs whose words change with a step, none of them protected: docs/design/m4.1-command-api.md (*Numbers*, sections 6 and 10, decisions 10 and 34), docs/design/m4.9-mcp.md (progress), and docs/design/m5.0-app.md (A9).

## 18. Waiting on a number

| | What waits | Now | Who, or which step, gives it | If it comes out otherwise |
|---|---|---|---|---|
| **W1** | The mesher | **settled:** Gmsh 4.15.2 | docs/study/simulation-mesher.md | Netgen behind the same request, which refused more real parts, and which no one `least` mended |
| **W2** | `least`, `per_turn`, `growth` | **settled:** size ÷ 5 and 12. `growth`, 0.3, isn't: nobody has measured how Gmsh can keep to it | the same, and SIM.4 for `growth` | three constants; free until a release. If Gmsh can't keep to a `growth`, the request and the read lose it |
| **W3** | The automatic size's rule | ∛V ÷ 10, √A ÷ 50, the larger. **Its source is a reseller's page,** not SolidWorks' own: GoEngineer's ([SOLIDWORKS Default Mesh Size](https://www.goengineer.com/blog/what-determines-default-mesh-size-solidworks-simulation)), which gives the constants in an image of the formula. SolidWorks' help says only that its size is "based on the model volume and surface area" (the UX study) | SIM.4, on how large the meshes come out: by this rule Gmsh made over 100,000 nodes of 28 of NIST's 29 files, and over 500,000 of six | the two constants, before the first release |
| **W4** | The solver's bits, Linux against macOS, over many shapes | alike on 54 generated studies, without the shim (run 51704458497); no mesh of a real part yet | the reference file's step, on the mesher's meshes | the shim is linked into `ccx` and the two compared again, which tells the platform's math from the build. Alike with it: the maintainer chooses the shim, with its file's licence, or (b). Different with it too: invariant 5 falls back to (b). Nothing else |
| **W5** | The balance's 16 and 10⁻¹²; what a direct solve can leave, its 16, and the 1,000 past which it's no rounding; a correction's 0.1%; and the known answer's 3% of what it missed, and `long` 10,000 | **settled for the meshes drawn here, and open for the mesher's.** By the balance the worst sound miss of 16.1's bodies is 1.04 times what a rounding is worth there, and the worst first answer of a stout body reads 9.0, of one two rollers barely hold at 164,565 nodes. 16 is 1.8 times that, and not the eight times it was to be: a first answer past it is corrected, never told of a fault for it, and each doubling lets a fault twice as large through. Where 10⁻¹² S is what decided a body's worst miss, no sound one missed by more than 5.2 × 10⁻¹⁴ S, of 64 such bodies. By what a direct solve can leave, no sound solve reads past 4.2. **The known answer's 3% and 10,000 are open for the mesher's meshes:** the least `long` of a wrong answer is 17,450, in rows, and of the mesher's 30 meshes of NIST's parts, nine are past 10,000 (7.4) | the answers by hand, on both platforms, 202,005 nodes on Linux, and the bodies of 7.4 drawn here. The mesher's: SIM.9's exit conditions, below | the constants. A sound body told of a fault; or, by what a direct solve can leave, any solve that reads past 8 of 16 on a body whose share missed again is 3% or less: the term or its limit is wrong, and 7.4 is opened again. Any that reads past 100 on a body no fault was put in opens the 1,000 |
| **W6** | The holding angle, 10⁻⁶ rad | **settled: it stands, and it can't go down.** Under 10⁻⁶ rad two solves agree and are wrong, 2% to 8% off at 10⁻⁸ rad and less, so this limit is what keeps such a study from being solved. Of 18 such blocks 5 are given wrong, and the solver misses 72% or more of a known answer on each. It isn't asked for one, since the `long` of these is 22 to 31. From 10⁻⁶ rad a block on two leaning rollers is given within 1.8 × 10⁻⁵ after correcting, at up to 40,425 nodes. Three or more normals within twice 10⁻⁶ of each other can be taken in more than one way, by the document's order | the answers by hand's step | the constant; it's in no file |
| **W7** | Section 9's constants: 10⁵ × R₀ for the shift, 10⁻⁶ for a mass, 16 × ρ for a free motion, 10⁻⁵ for the agreement, 10 for the greatest | read from one log of stout steel parts. The core's q has never been worked on `ccx`'s shapes, and no run has had a thin free part or a soft held one | the frequencies' step: the free cube at its own density, which the agreement must refuse, and by the rule, which must be right; 10³ and 10⁴ × R₀ beside 10⁵; 16.1's rubber strip and free strips; asked twice against once for as many | the constants. If the worst sound disagreement is over 10⁻⁵ at every shift, the step stops, and the choice is the maintainer's: fewer digits, or `ccx`'s shift as an input, a patch to its source |
| **W8** | The caps, the times, half the memory, and how many nodes a deck may name for its fixtures and loads | The mesher as chosen, past the cap: 1.2 to 1.3 GB and 198 to 268 s for six meshes of 1.8 to 2.0 million nodes on hosted Linux. On macOS up to 2.6 MB for each thousand nodes, none past 565,000 tried (docs/study/simulation-mesher.md). `ccx` not tried at the cap; no figure yet for the nodes a deck names | SIM.4's frame test, which also writes a deck whose fixtures and loads are all on one large face | `version`'s values, one more among them if the deck's naming needs a bound of its own; up is free, down refuses what ran |
| **W9** | That the core's stresses balance `ccx`'s own system to rounding | **settled for the meshes drawn here, and open for the mesher's:** they do, straight elements and curved ones, once a force has the rounding the solver leaves in it from its neighbours, from the loads, and, where it's told from a fault, from the whole body (7.4): 1.04 of 16 at the worst in 16.1's cases with straight elements, and 0.09 and 0.02 on the cylinder's and the pipe's | the answers by hand, and the mesher's bodies (below) | |
| **W10** | That `ccx` reads each number form to the double Rust does; that an `*EQUATION` holds a slant as section 6 writes it | read in its source | the solver step's golden cases, on both platforms | another form; `*TRANSFORM`, with the forces at its nodes turned too, which is measured to work |
| **W11** | That unused sets draw no warning | FreeCAD's decks have them | the same | the sets become `**` lines |
| **W12** | The mesher's edge numbers against the kernel's | **they agree:** in all 3,813 meshes checked, on both platforms, every piece lay on the edge it named, parts among them where two faces meet along two edges (NIST CTC 01 and CTC 03; run 51726020340) | the mesh worker's step, on the worker itself. **Still open:** the core can't tell when a piece has the number of another edge that joins the same two faces, so only a test on a part that has two such edges finds it | the edge found from the two faces it joins, the faces named where two edges join them |
| **W13** | `mesh_coarse`'s constant | none | the answers by hand, at several sizes | the code is never added |
| **W14** | A frequency's shapes as doubles in the results file | measured for a static step; a restart file's shapes repeat to the bit | the frequencies' step | seven digits |
| **W15** | 45 s and 600 s | one figure: some clients give up at 60 s | the live agent's run | words; 600 can go up |
| **W16** | That a mesh is the same from run to run, and whatever else the machine is doing | **settled:** it is, on one thread, for all 317 shapes meshed twice on Linux, four at once, and for the 316 both platforms meshed from the same size, at the automatic size | the mesher study | the mesher is mended, or Netgen takes its place |
| **W17** | What puts a peak at an edge: 1°, 91°, and an element's reach | reasoned; one emulated block for the 91° | the answers by hand, at several sizes | three constants, in no file; a warning may come or go |
| **W18** | Each case's bound in `cases.json` | the static ones' are in, each from what `ccx` missed it by on both platforms (tests/simulation/by_hand.py says how, and what each came to) | the step that adds the case: ten times the worst sound miss for an exact one; for a smooth one never over three times the finer mesh's error, or the case's floor where that's more; and for a published one the source's own error and the mesh's, each said | a case that needs more isn't sound: find why |

**What SIM.9 has to show of 7.4 before it's done** (W5, W9), on the mesher's own meshes and past what was tried here. Each is judged by the seven limits below, drawn once and reported as it comes:

| What | How many | And beside the seven limits |
|---|---|---|
| Joints drawn by the kernel and meshed by the mesher: slots and pockets that leave 0.001 to 0.000001 mm | as many as show it | Whether such a web is built and meshed at all, and whether any is given wrong. **This tests the known answer's 10,000 and 3%** |
| Real bodies by the mesher, meshes that aren't even among them | 200, and 30 real thin parts | How many are refused, and why each is. How many take a third solve |
| Large bodies, corrections and all | 10, of 100,000 to 165,000 nodes | What a direct solve can leave: none reads past 8, and none more for being larger |
| Poisson's ratio of 0.48 to 0.4999, and of −0.3 to −0.99 | 30 | |
| Bodies 10 m and 100 m from the origin | 30 | |
| Rollers leaning together by 10⁻⁶ to 10⁻⁵ rad, at 100,000 nodes and more | 12 | Under 10⁻⁶ section 2 refuses them before any solve |
| A strip that carries no load, out of a block that does | One case of section 16.1's | What theory promises of a correction is least there: a quarter of the last is left, not its square |
| A stress read from a thin part's answer | One case of section 16.1's: a foil pulled along its length at ν 0, exact | The thin cases here read reactions, and one end's movement |
| Corrections on both platforms | 20 bodies | The same verdict and as many solves on each, but where a correction is within a factor of two of 0.1% |

1. No answer given is over 0.1% off, and at most 1 in 100 are over 0.03%.
2. No sound body is refused by the known answer, but for a joint a hair thick, each listed.
3. No body that settles is refused whose first answer is within 0.5%.
4. No body that settles is told of a fault.
5. No body whose true answer isn't known is given one.
6. No fault put in on purpose gets an answer over 0.1% off.
7. No body that settles, and whose last correction is under 0.1%, is refused because its sum doesn't balance.

## 19. Decided, and how to undo it

By Fable on 2026-12-24, on the evidence of the four studies, **the maintainer's veto open on each.** The rulings are in the decisions log.

| Choice | Undone by |
|---|---|
| **1.1:** `studies` beside `features`, in ID order | `fmt` before the first release; after it, a format version, as for every FORMAT row |
| **1.2:** `bodies`, a list of one, the body's start | the same |
| **1.2:** `bodies` and `faces` hold bare strings, as every stored name in a part does. Objects (`{"face": "…"}`, `{"feature": "…"}`) were weighed for the day an assembly holds a study, and buy nothing then: an instance beside a name is a key an older Silico refuses, so that day needs a format version either way | `fmt` before the first release; after it, a `v` 2 of the type, whose reader is written once |
| **1.3, 1.4:** the words: `fixtures`, `fixed`, `roller`, `share` with `each` and `total`, `along`, `normal`, `reversed`, `automatic` | the same |
| **1.4:** `normal` into the face, while a named face points out | the same, and every stored force with it |
| **1.4:** no edge, no vector; **2.1:** no `normal` on a curved face; **1.3:** no roller on one | allowed later for nothing |
| **1.6:** `frequency`, `modes` above 0 Hz, no `loads` | `modes`' meaning: a new `v`; `loads`: an addition |
| **1.7, 1.9:** a study never stops an edit; the gate reads its text alone | tightening refuses files that are valid now |
| **1.8:** nothing of a result in the document | an addition, but a version after the first release: decide it with invariant 5 |
| **2.4:** no soft springs; the motions named | an option a study states, later |
| **3:** what `check` says and what it doesn't | a warning can be added, not taken back |
| **5.2:** folded elements straightened, and said | one step of a rule |
| **2.1, 10.2:** a face two names find is taken once, but refused in a force shared `each` | free until the first release |
| **7.1:** the stresses are the core's | none: at seven digits `ccx`'s own can't be checked on a thin part |
| **4, 15:** `ccx` on each platform's own math library, with no `libm` shim (2026-12-24, on run 51704458497) | the shim linked in `-lm`'s place, once the maintainer grants its file under a licence the GPL's version 2 takes. No stored bit of a static or frequency study changes |
| **7.4:** a miss judged against what rounding is worth there, component by component; every answer corrected, at most twice, and refused where that doesn't settle it; and the known answer asked past a `long` of 10,000, and before a fault is told of a solve that reads 1,000 or less, and refused where over 3% of what's missed of it is missed again | constants, in no file. What the read says of it, free until it ships |
| **7.5:** one point for every moment, and how a shared node is shared; **8:** six digits, compared as shown | free until the read ships |
| **7.6:** no estimate; half the memory, for each process | constants |
| **8:** a roller's edge warned of past 91° | the constant; a warning's code never |
| **9:** each frequency from the core's own quotient; asked again until the set is proved the lowest; the density scaled where a motion is free | inside the core, no file. With no scaling at all, the agreement for a free part is 10⁻³ and not 10⁻⁵ |
| **10:** `mesh_failed`, five warnings | never |
| **11.1:** cancelling a call doesn't stop its run, whatever its stage; the run holds the session's queue until it has its model | never, once clients rely on it |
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
7. The bound on nodes × the count of modes asked, and its 15,000,000.
8. A frequency study's `ccx` is asked again under the same run and stage, with no count of the asks shown but in `read_logs`.
9. The app and `silico serve` need all six workers and `ccx`.
10. `points` are found on the facets' four flat triangles, and each averages the tensor before its von Mises stress is taken.
11. `growth` is a slope, which is what Netgen's own 0.3 is, not a ratio.
12. Moments are in N·m, and a static deck holds no density.
13. `version` gives the memory bound as a share, `solve_memory_share`, not in bytes: the same answer on every machine.
14. A mesh that ran out of time isn't held against the next ask, though a pattern's step that hangs is.
15. A deck's nodes are where the model has them, not moved to the mesh's middle, which would lessen rounding far from the origin: R already allows for it, and a person who opens the deck finds the model's own coordinates.
16. A Poisson's ratio below 0 is taken: the materials design left that to this one.

**Hardest to undo:** the codes; the words in the document; `modes`' meaning; and a run that outlives its call. **Fable is least sure of** `share` as a key; `normal` in while a named face points out; the 1° of a sharp corner; and half the machine's memory.

**Left open:** a study's summary in the document (1.8); a study's own material; sizes on named faces; symmetry and hinges as fixtures of their own; a face held in one axis, or moved by an amount; a mass as a load; principal stresses and the greatest shear; the tensile strength as a second criterion for the safety factor, likely the material's key; a live memory figure beside the solve's clock; stopping one of two processes that solve at once; `cache_clear` for studies; and Windows.

## 20. The port note's questions, answered

| | | Here |
|---|---|---|
| 1 | Where a study lives | 1.1, beside `features` |
| 2 | What's saved | 1.8, nothing in the document; 11.3 |
| 3 | Bit-identity | 15, Trevin's, with yes recommended |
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
| 19 | When a result counts | 7.2, 7.4; 9 for frequencies |
| 20 | New numbers | the materials design; `Acceleration` here |
| 21 | Materials | the materials design |
| 22 | One body | 1.2 |
