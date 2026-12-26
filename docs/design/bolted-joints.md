# Design: bolted joints

**Status: a design, for review. It changes the document's format, so every choice marked FORMAT is for the maintainer's veto;** Fable decided them on 2026-12-24 (section 13). Nothing here is built, and nothing here is in the app: its dialogs wait for a prototype the maintainer approves.

A bolted joint is one thing: it says which holes a screw goes through and which screw it is. From that come the fit, the grip, the preload, the strength numbers, the screws you see and buy, and later the hold in an assembly and the preloaded screw in a simulation. The evidence and the options are in docs/study/bolted-joints.md (#786, *the study*); this says what's built.

**Three answers are recommended, awaiting Trevin,** since they say what *native* means. The design goes ahead on them, and section 13 says how to turn each round:

1. **A joint joins holes that stand on their own,** and one command drills and joins. It doesn't own its holes.
2. **A screw never changes length by itself.** The joint fails and names the length that fits.
3. **Screws aren't bodies.** They're seen, weighed, counted, and exported on request, apart from the part's bodies.

**His agreement is needed for one more thing:** new words in ARCHITECTURE.md's invariants 6 and 7, since a joint stands beside the timeline and isn't a step of it (section 1.1).

It stands on docs/design/quantities-and-materials.md (#794, *the materials design*) for forces, stresses, and a body's material. *M7.0* is docs/design/m7.0-parameters.md; *D6* and its like are docs/design/m2.1-document-format.md's; *the tool ruling* is Fable's of 2026-12-24 on the MCP tool list; [ecss], [5020b], and [wileman] are the study's sources.

## 1. In the document (FORMAT)

A 60 × 40 × 10 cover on a 60 × 40 × 20 base, both aluminium, two M8 screws tapped into the base. This document is the design's running example and its done test, laid out here to be read, not in canonical form:

```json
{
  "silico": 1,
  "units": {"length": "mm", "resolution": "1nm"},
  "naming": 11,
  "materials": [
    {"id": "a6082t05", "name": "6082-T6, as tested", "density": 2700, "elastic_modulus": 70000, "poisson_ratio": 0.3, "thermal_expansion": 23.4, "yield_strength": 250, "shear_strength": 180}
  ],
  "material": "a6082t05",
  "features": [
    {"id": "b0000001", "type": "box", "v": 1, "name": "Cover", "position": [0, 0, 20], "length": 60, "width": 40, "height": 10},
    {"id": "b0000002", "type": "box", "v": 1, "name": "Base", "position": [0, 0, 0], "length": 60, "width": 40, "height": 20},
    {"id": "s0000001", "type": "sketch", "v": 1, "name": "Screws", "plane": {"face": "b0000002.box.Face6", "x": "+x", "reversed": false}, "points": [{"id": "e0000001", "x": 15, "y": 20, "construction": false}, {"id": "e0000002", "x": 45, "y": 20, "construction": false}], "lines": [], "circles": [], "arcs": [], "constraints": []},
    {"id": "h0000001", "type": "hole", "v": 1, "name": "M8 clearance", "base": "b0000001", "sketch": "s0000001", "diameter": 9, "head": {"type": "none"}, "extent": {"type": "through_all", "reversed": true}},
    {"id": "h0000002", "type": "hole", "v": 1, "name": "M8 tapped", "base": "b0000002", "sketch": "s0000001", "diameter": 6.8, "head": {"type": "none"}, "extent": {"type": "blind", "depth": 16, "drill_point": {"type": "angle", "angle": 118, "depth_to": "shoulder"}, "reversed": false}, "thread": {"diameter": 8, "pitch": 1.25}}
  ],
  "joints": [
    {
      "id": "k0000001",
      "type": "bolted",
      "v": 1,
      "name": "Cover screws",
      "holes": [{"feature": "h0000001"}, {"feature": "h0000002"}],
      "screw": {"standard": "ISO 4762", "class": "8.8", "thread": {"diameter": 8, "pitch": 1.25}, "length": 25, "thread_length": 25, "head": {"type": "cylinder", "diameter": 13, "height": 8, "bearing_diameter": 12.33}, "proof_strength": 580, "yield_strength": 640, "tensile_strength": 800, "shear_strength": 480, "elastic_modulus": 210000, "thermal_expansion": 11.5, "density": 7850},
      "head_washer": {"standard": "ISO 7089", "class": "200 HV", "inner_diameter": 8.4, "outer_diameter": 16, "thickness": 1.6, "elastic_modulus": 210000, "thermal_expansion": 11.5, "density": 7850},
      "end": {"type": "tapped", "least_engagement": 12},
      "preload": {"type": "torque", "torque": 21, "turned": "head", "thread_friction": 0.12, "head_friction": 0.12, "scatter": 0.25, "face_friction": 0.15, "roughness_rz": "under_10"},
      "loads": [{"name": "lifting", "axial": 2000, "shear": 300, "moment": 0, "entry": 0.5, "on": [0, 1]}],
      "temperatures": {"assembly": 20, "least": -20, "most": 80},
      "fingerprint": {"screws": 2, "grip": [11.6, 11.6], "engagement": [13.4, 13.4]}
    }
  ]
}
```

Through two plates, the end is a nut instead:

```json
"end": {"type": "nut", "standard": "ISO 4032", "class": "10", "thread": {"diameter": 10, "pitch": 1.5}, "width_across_flats": 16, "height": 8.4, "bearing_diameter": 14.6, "proof_load": 60300, "elastic_modulus": 210000, "density": 7850, "least_protrusion": 3, "washer": {"standard": "ISO 7089", "class": "200 HV", "inner_diameter": 10.5, "outer_diameter": 20, "thickness": 2, "elastic_modulus": 210000, "thermal_expansion": 11.5, "density": 7850}}
```

**1.1 `joints`, beside `features`.** A joint reads the bodies as finished and nothing is built from it, so a place in the timeline would say nothing true: a pocket cut last, under a head, changes the joint, and it must.

- It comes after `features`, in ID order, and is left out when empty, so every document written today keeps its bytes.
- **"A document holds `features` or `instances`, never both; `joints` may stand beside either."** docs/roadmap/m8-assembly.md (#787) has `joints` in an assembly; a joint is the same object in both. A part takes only `bolted` there, since a part's bodies don't move.
- `id` is 8 characters, unlike any feature's, material's, or other joint's. `v` is the type's own. `suppressed` and `note` are as a feature's.
- **Two of ARCHITECTURE.md's invariants change, and need Trevin's agreement before anything is built on them.** One wording serves this design, the assembly plan, and the simulation design:
  - 6: "The file stores the feature timeline (in an assembly, its instances instead), any parameters and materials, and what stands beside the timeline: joints and studies. It never stores B-rep, a mesh, or a study's results: those are rebuildable caches and are never committed. No LFS."
  - 7, at its end: "An instance, a joint, or a study isn't a feature: it reads finished bodies, makes and changes none, and no feature reads it."

  Both hold here. Drilling and joining in one command (section 6.3) writes ordinary holes and then a joint that names them: the joint reads the holes, and no hole reads the joint.

**1.2 A joint's keys:**

| Key | | |
|---|---|---|
| `holes` | required | 2 to 10 entries, one a plate, from the head to the nut or the tapped plate (section 2) |
| `screw` | required | below |
| `head_washer` | optional | below |
| `end` | required | `tapped`, with `least_engagement`; or `nut`, with the nut, `least_protrusion`, and an optional `washer`. The least lengths are what the design asks for: thread in the plate, or past the nut |
| `preload` | optional | whole or not at all (section 4). Without it the joint is judged on fit alone, and a load's checks are null, naming it |
| `loads` | optional | 1 to 100, each a case of its own, never summed, each on **one screw** (below) |
| `temperatures` | optional | `assembly`, `least`, `most`, °C, `least` not over `most` |

**A load says how it acts,** since the model can't: a joint's loads are typed numbers, with no point and no face, and the same force does very different things by where it's hung. A load is all that reaches the screw but a twist: along it, across it, and tipping the joint. A study gives the same (section 9). Every key is required in the document:

| A load's key | |
|---|---|
| `name` | unlike the others' |
| `axial` | N, 0 or more, along the screw, pulling the plates apart |
| `shear` | N, 0 or more, across it |
| `moment` | N·m, 0 or more: how hard the load tips this screw's joint about the faces that meet. **For a load to one side of the screw, `axial` times how far off the axis it acts. For a load across the screw, `shear` times how far from those faces it acts.** Both, where it has both: `"=load * arm"` keeps the arm in the file. Screws side by side, across the arm, each take their part of it, as they do of the load. It's 0 only for a load on the axis or all round it whose `shear`, if any, acts at those faces, as a pull in a plate's own plane is taken to; or where screws farther along the arm, or the rest of the part, hold the tipping, and then `axial` has in it what holding it pulls on this screw |
| `entry` | 0 to 1, the study's n: how much of the plates lies between the planes the axial load comes in at. **1 is a load that comes in under the head and the nut, 0 one at the faces that meet,** where the screw feels none of it until they part. 1 is the value to give in doubt: the most a load puts on the screw while the plates and washers stay flat. 0.5 is halfway through each of two plates. It's read with `axial` alone, for what the screw carries: what a `moment` pulls is taken whole whatever it is, and separation and slip take all of the load |
| `on` | the two parts the load pulls apart, by their places in `holes`, the lesser first: `[0, 1]`. With three or more it's what tells a gasket the load passes from a bracket pinched between two blocks. An entry added to `holes` or taken out moves what a place means, so read it again then |

- **What still can't be said** is a load that pulls on the head or the nut itself, which puts more on the screw than one under them: 0.27 of it against 0.20, on joint B meshed. No head or nut in the first tables has anything to pull on; it comes with the first that has, an eye bolt or a stud. **Nor can a twist:** a load across one screw that also turns the plates about it, an arm held by one. Only their friction holds that, and `slip` doesn't count it, so it says so, `no_twist` (section 4.4).
- **A load is one screw's, and the core splits nothing.** An even split is right only for a load through the middle of the group: the study's four M10s carry 2,573.9 N at worst where an even split says 1,000. A cover's load gets there by an expression, `"=p * pi * (bore / 2) ^ 2 / bolts"`. The read gives each load times the screws beside it, to check against.

**1.3 The hardware.** Its keys are the materials design's whole words, in its units:

| | Keys |
|---|---|
| `screw` | `standard`, `class`; `thread` (`diameter`, `pitch`), `length`, `thread_length`, `head` (`type`, `diameter`, `height`, `bearing_diameter`); `proof_strength`, `yield_strength`, `tensile_strength`, `shear_strength`, `elastic_modulus`, `thermal_expansion`, `density` |
| a washer | `standard`, `class`; `inner_diameter`, `outer_diameter`, `thickness`; `elastic_modulus`, `thermal_expansion`, `density` |
| a nut | `standard`, `class`; `thread`, `width_across_flats`, `height`, `bearing_diameter`; `proof_load`, `elastic_modulus`, `density` |

- **The designation and its numbers are both stored, and only the numbers are read.** A corrected table never moves a part or a check. `standard` and `class` name the row, for a parts list and for `library_differs`; each is closed to the tables this Silico has. A special screw leaves both out.
- **The strengths, moduli, expansions, and densities may be left out** (the last group in each row). A number that needs one is then null and names the key. The dimensions are required.
- **`head.type`** is `cylinder`, the only one yet. Hex and countersunk heads come with their tables.
- **A nut stores a load, not a stress:** that's what ISO 898-2's public tables print (M10, class 10: 60,300 N), and no row holds a number worked out from another.
- **`thread` is one object** in the screw, the nut, and a hole, so an inch thread's `per_inch` is added once: 25.4/11 mm isn't a whole number of nanometres.

**1.4 A tapped hole says so.** `hole` gains an optional `thread`, after `extent`. `diameter` stays the tap drill's, and the thread runs the whole wall. It changes nothing that's built: no name, no key, no fingerprint. The gate asks only that `diameter` is under `thread.diameter`, so going up a size sets the thread first, and going down the drill first; the joint's suggestion says which. Threads are never geometry (the study, 6.5).

**1.5 Expressions.** `least_engagement`, `least_protrusion`, `torque` or `force`, and a load's `axial`, `shear`, and `moment` take one. Everything else is a number: a row's facts, the frictions, `scatter`, `entry`, `on`, the temperatures, and `thread` and `length`, which name a row. An expression in one of those would move the size and leave the head and the strengths of the old one.

**1.6 What the gate checks** is the text, and what kind of thing each ID names: types and ranges, each object's own rules (`thread_length` not over `length`, a `preload`'s keys for its `type`), each entry's feature there and a `hole`, `linear_pattern`, `polar_pattern`, or `mirror`, the caps. **It has no rule between two of a joint's own keys, nor between a joint and anything else.** An edit sets one field, so such a rule would lock both. What doesn't fit is the joint's error at the rebuild (section 3), and a change of size is a run of edits, each taken.

Ranges: lengths and diameters above 0 and at most a kilometre, `pitch` under `diameter` ÷ 1.226869 so a root is left, frictions above 0 and at most 1, `scatter` 0 up to but not 1, `torque` and `force` above 0 and at most what their types hold, a load at most 10⁹ N, its `moment` at most what a torque holds and its `on` two whole numbers, the first under the second, strengths, moduli, and expansions as a material's, temperatures from −273.15 to 10,000 °C. The pitch is judged in whole nanometres (1,000,000 × `diameter` over 1,226,869 × `pitch`), as the strength judges it (section 4), so no thread the gate takes is one the arithmetic refuses. At most 1,000 joints. The gate's own refusals, each `invalid_input` on the joint, paths from its top:

| Refusal | Parameter | Message, and suggestion |
|---|---|---|
| An ID used before | `id` | as two features' today, naming both |
| Another type, in a part | `type` | `a part's joints are bolted, and this one is "revolute"`; `an assembly holds the joints that move` |
| An entry with no kind in it, or two | `holes.0` | `holes.0 has feature and walls, and an entry has one` |
| An entry that names another kind of thing | `holes.0.feature` | `s0000001 is a sketch, and an entry is a hole, or a pattern or mirror of one`; for an ID nothing has, `reference_broken`, as a `base`'s |
| Two loads of one name | `loads.1.name` | `loads.0 is "lifting" already` |
| A load that doesn't say whether it tips the joint | `loads.0` | `loads.0 has no moment`; `what the load tips the joint by, in N·m: axial times how far off the screw's axis it acts, plus shear times how far from the faces that meet. 0 only on the axis or all round it, or where screws farther along or the rest of the part hold it, and axial has what that pulls` |
| One that doesn't say what it pulls apart | `loads.0` | `loads.0 has no on, and the joint has 3 parts`; `which two does the load pull apart: [0, 2] for the outer two, as with a gasket or a shim between them, or the pair with the middle one in it where the load is on that`; with 2 parts, `[0, 1], its two` |
| Thread longer than the screw | `screw.thread_length` | `the thread is 30 long, and the screw 25`; `set screw whole, by its row: {"standard": "ISO 4762", "class": "8.8", "thread": {"diameter": 8, "pitch": 1.25}, "length": 25}` |
| A pitch that leaves no root | `screw.thread.pitch` | `a pitch of 7 leaves nothing of an 8 mm screw` |
| A friction, a scatter, or a roughness left out | `preload` | `preload has no scatter`; `0.25 is usual lubricated, 0.35 as received` |
| More than its cap | `holes`, `loads` | `the joint has 11 entries, more than the 10 it may have` |

## 2. Reading the holes

**2.1 An entry** has one kind in it:

- `{"feature": "<id>"}`: every hole of a `hole`; or of a pattern or mirror whose `copies` has holes, the originals and every copy.
- `{"walls": ["<name>", …]}`: exactly these cylindrical walls, by stable name, at least one. For an import's hole or a pocket's, for a whole-solid mirror's, and for leaving some holes out: a joint that means four of eight lists four.

**2.2 Screws.** Each wall is a face of a finished body with an axis and two ends. The walls of the first entry are the screws, one each, and every other entry must have one wall for each:

- **Parallel** by the test `center_distance` uses for two cylinders, 0 between their axes at the nanodegree, and apart by what it reads, to the nanometre. So an agent can measure what the joint judges, and `elements` gives each axis. (`angle` takes no hole's wall today.)
- **A straight screw must pass.** Two clearance holes H₁ and H₂ across let a screw d through while their axes are within (H₁ − d)/2 + (H₂ − d)/2; more than two, while one place is inside them all. A tapped hole holds the screw on its own axis, so its term is 0, and so is that of a hole too small, which is an error of its own. In the example that's 0.5 mm.
- **A hole with no partner is refused,** naming it, how far the nearest is, and what the clearances allow; its `candidates` are the walls that did pair, which are the names to write: up to a hundred here, where a broken name's stop at five. So are two holes of one plate that take one screw, and a hole already in another joint.
- At most 1,000 screws.

**2.3 Plates.** Along each screw, from the head:

- **A plate's start and end are its body's faces there, not its wall's ends.** From each end of the wall, the hole's own faces about the axis (a chamfer's cone, a counterbore's floor and wall) are followed outward, while each goes on along the axis, to the face they open in. Else a deburring chamfer where two plates meet reads as a gap. Which faces share an edge is in the body's last step's `History::topology`, which the model keeps; an import's step returns it too.
- **Positions are rounded once,** to the nanometre, from the head's seat; every length after that is a sum of integers. So the thicknesses add up to the grip, and "exactly enough thread" passes: in floats, 50 − (1.6 + 21.3) falls short of 27.1.
- **Plates 0 or 1 nm apart meet;** 2 nm or more, a gap or an overlap, is refused with its size.
- **A wall belongs to the finished body it's a face of.** Two neighbouring entries on one body are refused, since nothing is clamped between them; so is a wall in two faces, since a plate is one layer.
- The walls must come in `holes`' order. Which way a hole was drilled says nothing of where the head is.

**2.4 Seats.** The head sits on the first flat face square to the axis going out from its wall: a counterbore's floor, or the plate's face. The nut the same, at the other end. The grip runs from seat to seat, or to the tapped plate, washers included.

- The seat's inner edge is one whole circle about the axis, and what bears (the washer's `outer_diameter`, else the head's or nut's `bearing_diameter`) lies inside the seat's every other edge.
- In a counterbore, the washer or the head is no wider than the counterbore.
- A washer's hole passes the screw. A bearing diameter is more than the seat's inner edge, and than its washer's hole. A washer is wider than its own hole, and than the seat's inner edge.
- How far the seat's other edges are is worked out for lines and circles; for any other curve the kernel measures it, once a rebuild (section 5).

## 3. Fit, and what's said when it fails

Every row is an error of the joint: `feature` is its ID, `elements` the walls or faces, and the code `invalid_input` but where it says otherwise. **No error code is added.** Only a suggestion reads the tables.

| Fault | Parameter | Message, and suggestion |
|---|---|---|
| A wall that's gone | `holes.1.walls.0` | `reference_broken`, worded as a fillet's edge, with candidates |
| A feature that didn't build, in the chain of a body its holes are in | | blocked on the first of them, as M2.4 blocks. Not only the holes: a pocket under the head that fails leaves the body as it was before it, and the joint would read clean on that |
| A hole that's suppressed while the joint isn't, as a merge can leave it | `holes.1` | `h0000002 is suppressed, so there is no hole here to join`; `suppress k0000001 too, or unsuppress h0000002` |
| The kernel failing, or stopped, while it measures | | the worker's own code and words, as a feature's; what it would have measured is null |
| A pattern with no hole in it | `holes.0` | `r0000001 copies no hole`; `list a hole, or a pattern whose copies names one; name a whole-solid copy's walls one by one` |
| No partner | `holes.0` | `h0000001's hole at (75, 20) has none in h0000002 within the 0.5 mm a straight M8 allows: the nearest is 30 mm off`; `leave it out by listing the walls that pair, or drill the other plate` |
| Nearly a partner | `holes.1` | `… 0.8 mm off, and a straight M8 allows 0.5`; `move one, or widen h0000001's holes to 9.6` |
| Not parallel; two on one screw; out of order; in two joints | `holes.1` | `… is 0.5° off h0000001's axis`; `h0000002 has two holes one screw would pass through`; `h0000002 comes before h0000001 along the screws`; `h0000001's hole is k0000002's already` |
| Plates apart or overlapping | `holes.1` | `h0000001's and h0000002's bodies are 0.2 mm apart at the screw` (`overlap by 0.2 mm`); `close it in the model, or list the body between them, with a hole of its own` |
| Two entries on one body; a wall in two faces | `holes.1` | `h0000001 and h0000002 are holes of one body, so nothing is clamped between them`; `h0000001's wall is 2 faces at this screw, and a plate is one` |
| Clearance hole too small | `holes.0` | `h0000001's holes are 9 across, and the screw 10`; `ISO 273 gives M10 10.5 (fine), 11 (medium), or 12 (coarse)` |
| Another thread | `holes.1` | `h0000002 is tapped M8 × 1.25, and the screw is M10 × 1.5`; `set h0000002's thread to {"diameter": 10, "pitch": 1.5}, then its diameter to 8.5, ISO 2306's drill` |
| Not tapped, at a `tapped` end; tapped, at a `nut` | `holes.1` | `h0000002 has no thread, and the joint ends in a tapped hole`; `set its thread, or give the joint a nut` |
| A last wall no hole made, not between D1 and D2 | `holes.1` | `the wall is 7.5 across, and an M8 × 1.25 thread is cut in a bore from 6.646835 up to 7.188101` |
| The nut's thread; its washer or the head's too small | `end.thread`; `end.washer.inner_diameter`, `head_washer.inner_diameter` | `the washer is 8.4 inside, and the screw 10` |
| No seat; no room on it | `holes.0`; the key compared | `the head has no flat face to sit on: h0000001 opens in a cylinder`; `the washer is 16 across, and the seat 14 at its narrowest` |
| Too short | `screw.length` | `an M8 × 25 has 8.4 mm of thread in h0000002, and the joint asks for 12`; `an M8 × 30 has 13.4: set screw to {…}`, its row's keys written out, as for the gate's row above. So the next three |
| The thread in the plate shorter than asked | `end.least_engagement` | `h0000002 is tapped for 10 mm, and the joint asks for 12, so no screw will do`; `tap it deeper, or ask for less` |
| Too short for a nut | `screw.length` | `an M10 × 40 ends 2.4 mm short of the nut's far face`; `an M10 × 50 ends 7.6 past it` |
| Too long for a blind hole | `screw.length` | `an M8 × 30 goes 18.4 mm into h0000002, whose wall ends at 16`; `an M8 × 25 goes 13.4`, or, where no standard length is both, `no standard length is from 23.6 to 24.1: drill deeper` |
| The shank meets the thread | `screw.thread_length` | `14 mm of the screw has no thread, and its grip is 11.6, so it can't tighten` |
| No one length for every screw | `screw.length` | `the screws need from 23.6 to 43.6 mm`; `make a joint for each length` |
| A load on a part that isn't there | `loads.0.on` | `loads.0 is on 0 and 2, and the joint's entries are 0 and 1`; `name the two it pulls apart` |
| `turned` the nut, with no nut | `preload.turned` | `the joint ends in a tapped hole, so there is no nut to turn` |
| The fingerprint isn't what's built | | `drift`, as a feature's |

The thread that counts is what lies in both the screw's threaded length and the hole's wall.

**A change of size is told, not done.** Setting `screw` to an M10 on the example leaves the joint failing three times: `holes.0`, `holes.1`, and `head_washer.inner_diameter`, each naming the size that fits. **Trevin was told at first that a change of size would resize the holes,** and has been told since that it's carried as words, not as a rewrite. A rewrite of the holes alone wouldn't be right: the washer, the engagement, and above all the torque change with the size, and 21 N·m left on an M10 gives it 0.38 of its proof load without a word. A rewrite can be added without touching a file.

**The joint alone fails.** Nothing reads a joint, so nothing is blocked by its error: bodies rebuild, export, and measure, and an edit or a commit that leaves it failing is taken. `check` reports it and exits as for any error.

**A warning,** `joint_past_limit`, one a joint, where a check's ratio, as shown, is under 1, or where nothing is left of the preload, loads or none (section 4). It never fails anything. `parameter` is `loads.0`, or `preload` for a check with no load; `elements` are the walls of the screws concerned:

```json
{"code": "joint_past_limit", "message": "k0000001 \"Cover screws\": tightening is past its limit, 665.928 MPa against 640, a ratio of 0.961065, at 2 of 2 screws", "feature": "k0000001", "elements": ["h0000001.hole.Face(G wall s0000001.sketch.Vertex.e0000001)", "h0000001.hole.Face(G wall s0000001.sketch.Vertex.e0000002)"], "elements_total": 2, "parameter": "preload", "cause": "screw_proof is past its limit too, 0.972798 under \"lifting\"", "suggestion": "lower the torque, narrow its scatter, or take a stronger class or a larger screw", "candidates": [], "ranking": [], "advice": null}
```

**A second,** `joint_may_pry`, one a joint, where a plate a load is on may bend and lever on the screw, which then carries more than its checks say (section 4.4). `parameter` is the load of the greatest pull among those that do so at any screw, the first on a tie; the plate named is the thinnest, the first in `elements`' order on a tie; `elements` are the walls of the plates that may bend, at the screws where they do; and `cause` is null, or names the other loads by their pull, `also under "proof" and 2 more`. On a 4 mm plate over a 20 mm one, four M10s:

```json
{"code": "joint_may_pry", "message": "k0000001 \"Flange screws\": under \"lifting\" a plate may bend and lever on the screw, which then carries more than screw_most says: h0000001's body is 4 mm thick at an M10 screw, and such a plate is taken to bend from 3355.8 N, where the pull is 12000 N, at 4 of 4 screws", "feature": "k0000001", "elements": ["…"], "elements_total": 4, "parameter": "loads.0", "cause": null, "suggestion": "make the plate 10 mm thick or more, tighten harder, share the load among more screws, or bring the load in at the screw; or check the joint with its plates meshed", "candidates": [], "ranking": [], "advice": null}
```

`library_differs`, the materials design's, covers hardware by the same rule: its size's row by `standard`, `thread`, and `length`, its strengths' by `class` and `thread`. A screw longer than it need be is no warning; the read gives `shortest_standard_length`.

## 4. Strength

Arithmetic in the core, on the study's section 2, whose row numbers these are. It needs no worker but for the width and the edge.

**4.1 `preload`** is a torque or a force:

| `type` | Keys |
|---|---|
| `torque` | `torque` (N·m, the nominal the scatter is about, not the most), `turned` (`head` or `nut`), `thread_friction`, `head_friction` (under what's turned), `scatter`, `face_friction`, `roughness_rz` |
| `force` | `force` (N), `scatter`, `face_friction`, `roughness_rz`; `thread_friction` optional: left out, the screw is pulled and not turned, so tightening has no shear, and the read says so |

- **Every one is given; nothing is assumed.** A missing friction or scatter is refused, and the suggestion gives the usual values: 0.12, the middle of [ecss]'s class B, and a scatter of 0.25 lubricated or 0.35 as received.
- **`scatter`** is a proportion each way. Of [5020b]'s 30 measured preloads, 8 are outside ±25% and 3 outside ±35%. So the read gives a range, never one force.
- **`roughness_rz`** is `under_10`, `10_to_40`, or `40_to_160`, µm: the bands of [ecss]'s Table 6-3, for settling. Rz, not Ra.
- **The friction ring** runs from the hole of what the turned part sits on, its washer's or else the seat's inner edge, to its `bearing_diameter`; its mean diameter is halfway. In the example that's 8.4 to 12.33.

**4.2 From it, in order:**

1. **The nominal** (row 9), and the least and most, each by `scatter` (row 10; the wrench's own tolerance is left out, and said).
2. **The screw's give** δb and **the plates'** δc (rows 2 and 3: VDI's cone as [ecss] has it, layer by layer, a sleeve where it would pass the width), and the share φ (row 6). The cone starts at the head's `bearing_diameter`; with a nut, at the lesser of the head's and the nut's, at both ends. Each layer's hole is the wall's diameter, a chamfer left out.
3. **Settling,** counted (row 11): 3 µm in the thread, and the table's for each face under a head or nut and each joint of plates and washers. One figure for the joint: the table's shear column if any load has a `shear` above 0 or there are no loads, else its axial one. Off the least only.
4. **Heat** (row 12), signed: what the preload gains at `least` (cold) and at `most` (hot). A steel screw in aluminium gains hot and loses cold; a stainless screw in steel the other way.
5. **The pull,** what a load comes to on the screw's axis: `axial` + `moment` ÷ `heel`. Once a load has tipped the plates open on one side, they press on the other alone, about their heel, and the screw holds the load and the heel's press. A bracket's 1,000 N, 40 to one side, its heel 15 behind the screw, pulls 3,667 N; so does any plate, thick or thin. **`heel` is the least of the way to the plates' edge (4.3) and 1.5 times the body's thickness,** the thinner of the two parts `on` names, a tapped one as thick as its hole's wall is long: past that a plate bends away and doesn't press. The 1.5 is drawn from our own meshed brackets, whose heels were 1.4 to 2.7 thicknesses out, one of the fourteen under it; under a moment alone, where they were 1.3 to 1.5 in plates of 5 and 10 mm, the pull that opens them so far is past `separation`'s limit already. It's no standard's.
6. **What's left** in the plates: the least, less settling, plus the lowest of cold, hot, and 0; never under 0. **The screw's most:** the most, plus the highest of cold, hot, and 0, plus φ × (n × `axial` + `moment` ÷ `heel`); or the pull alone where that's more, the plates having parted. What the moment pulls is taken whole: the heel presses at the faces that meet, so all of the plates carry it to the head, and meshed, from a pull of half the preload on 10 mm plates, a moment alone puts more on the screw than even an n of 1 would (section 4.4). That's all of it for plates that stay flat.

**4.3 The width** the cone may reach is the model's, never typed: the least of the plates' own. A clamped plate's is twice the lesser of

- the way to the plate's edge: from each of the hole's own faces between the plate's two ends, its least radius plus its least `distance` to any face not the hole's nor one it opens in;
- half the way to the nearest other screw, of this joint or another, on a parallel axis, whose hole in that body overlaps this one's along it ([ecss] 7.6.2.8). Any other hole there is a face, and the first rule has it: one across a bracket, or in line with this one in a channel's other ear.

On a tie the face is named, and the joint's `width` is the least of the plates', each of which the read gives. Too narrow a width isn't safe everywhere: it raises the screw's share, which is safe, and lowers what settling and heat take, which isn't for separation and slip. **Past 8/3 of the diameter the cone starts at** the read says `width_past_checked`, false on C (2.43) and true on B (2.74): that's the one measured joint we have ([wileman], 100 mm on 37.5, its bearing assumed), where the cone gives 5.32 × 10⁶ N/mm and the tests 5.11 and 5.54. The solver study's meshed joint, at 3.53, may raise it.

**`edge`,** the farthest the heel can be, is the least of the first rule over the clamped plates and, for the tapped plate, the way from the axis to the nearest edge of the face its hole opens in, the hole's own rim left out: that face is where the plates press, and the first rule would measure the floor under a blind hole. In the example it's 15, to the parts' ends, and stays 15 on a base 19 thick. A neighbouring screw's hole doesn't count, in a clamped plate or on that face, since the plates press past it; any other hole's rim does. So `edge` and `width` aren't bound to each other: two screws 20 apart have a width of 20, and an edge as far as the plates reach.

**The tapped plate's own width is twice the way to that same edge,** since the cone ends on that face, and its `width_from` is the face over the edge: a cover 60 wide on a tapped post 16 wide has a width of 16 and an edge of 8. Left at 60, the screw's share would read 0.174 where 0.271 is right.

**4.4 The checks.** Each gives `check`, `load`, `value`, `limit`, `ratio`, `from`, and `assumes`:

| Check | Value | Limit | |
|---|---|---|---|
| `tightening` | √(σ² + 3τ²) at the most preload, both stresses grown with it, τ on π·ds³/16 (row 14) | the screw's `yield_strength` | MPa |
| `screw_proof` | the screw's most | `proof_strength` × As | N |
| `nut_proof` | the screw's most | the nut's `proof_load` | N |
| `separation` | the pull | what's left | N |
| `slip` | `shear` | `face_friction` × (what's left − `axial`), never under 0 | N |
| `head_pressure`, `nut_pressure` | the screw's most, over the ring from the seat's inner edge to what bears: the washer's `outer_diameter`, else the head's or nut's `bearing_diameter` | the plate's `yield_strength` | MPa |
| `stripping` | the screw's breaking load, `tensile_strength` × As | the thread's stripping load (row 16) | N |

- **`ratio` is limit over value,** worked from both unrounded and then rounded, least first; under 1 is past the limit. There's no factor, and no word like *safe*: a factor belongs on the load, and standards use a different one for each failure. A capacity of nothing gives 0. A value of nothing gives null, listed last.
- **Separation and slip** take all of the load off the plates (rows 8 and 13), since a stiffness chosen to be safe for the screw isn't for the plates. Separation under a lever says when the screw must carry more than is left, not when the near side first opens, which is sooner. Slip reads `axial` and not the pull: the heel presses with what the moment adds.
- **What a check rests on is in the check,** as data, since a ratio above 1 reads as a pass. For a check under a load, `assumes` lists:
  - `no_moment`, on every check but slip, where the load's `moment` is 0 and its `axial` or `shear` isn't: the value holds only if nothing tips the joint, or what holds the tipping is already in `axial`.
  - `no_twist`, on slip, where its `shear` is above 0: nothing turns the plates about this screw, or other screws hold that, and what holding it puts across this one is in `shear`. On joint B, 2,000 N at the end of a 50 mm arm turns the plates by 100 N·m, where their friction holds 43 to 61, and `slip` reads 2.15.
  - `plates_flat`, on every check, where the pull is above 0: the plates are taken not to bend.
  - `settling_guessed`, on separation and slip where they have a ratio, if settling is taken as 5% for want of a give (below): too little on every joint we worked.

  They're in this order. `tightening`, `stripping`, and a check with no load have `[]`. It's a closed list, added to as limits are found.
- **A thin plate that may bend is flagged.** Where a clamped plate the load is on is thinner through its body at the hole than the screw's diameter, it's taken to bend from a pull of the preload's most × its thickness ÷ (5 × the diameter): a fifth of the preload for one just under the diameter, a fiftieth for one a tenth of it. Past that the load's `may_pry` names it, with that pull, and `check` warns (section 3). The screw's checks still give what the formula has, and say `plates_flat`.
  - The body is the plate's whole thickness at the hole: what's left under the head, and the counterbore's depth. A tapped plate isn't flagged, nor a gasket the load isn't on, nor a plate of a diameter or more.
  - The 5 is a line drawn under every load at which a screw first had more than an `entry` of 1, or of a half, gives, in round joints meshed at a tenth to a whole diameter thick (the study, *Joints meshed*). It's no standard's. It hasn't been tried under a moment, nor on a plate thick at its hole and thin beside it, a boss or a rib, which goes unflagged; so `prying` stays in `not_judged`.
- **`not_judged`** is in every answer: `prying`, `bending`, `shear_past_slip`, and `fatigue` always; `temperature` when none is given; `washer_pressure` where there's a washer (no standard we found guarantees one a yield strength, and a hardness isn't one); `nut_corners` in a counterbore; `washers_overlap` where two do; `thread_tolerance` at a tapped end; `plate_over_hole` where a plate has no share of the force under it (below); `one_side_opening` where a load's `moment` is above 0; `hot_strength` where the temperatures are given and `most` is above 20, since every strength here is a material's at 20 °C (class 8.8's yield is 540 MPa at 200 °C for 640, by [Würth](https://www.wuerth-industrie.com/web/media/en/pictures/wuerthindustrie/technikportal/dinokapitel/Kapitel_01_DINO_techn_Teil.pdf)); `inner_pressure` with three parts or more, or a tapped end, since only the faces under the head and the nut are judged, and a soft plate between two hard ones can be crushed.
- **Where a number isn't on the safe side,** the read's schema and docs/mcp.md say so:
  - *Stripping* takes the thread at its nominal size. At the loose end of an ordinary fit (6g in 6H by ISO 965: a screw 7.760 across at least, as [Threadspec](https://threadspec.org/metric/m8/) and [Wikipedia](https://en.wikipedia.org/wiki/ISO_965) give it, in a thread whose pitch diameter is 7.348 at most, as [Trojan](https://www.trojansf.co.uk/technical/metric-threads) and [AMES](https://amesweb.info/Screws/metric-internal-thread-dimensions-chart.aspx) do) an M8's thread in the plate has 0.765 of that area, and [ecss] 7.10.11 works from the limits.
  - *Settling* is a table's. [ecss] 6.4.2 says an aluminium thread can double it: at 20 µm the example keeps 5,966.98 N, not 8,380.24.
  - *Pressure* takes the washer's whole face, and a washer bends.
  - *The share* takes a washer as a flat ring that's squeezed, and a washer bends. In seven joints meshed with washers, the screw took up to 0.05 more of a load under the head and nut than the formula gives (0.168 for 0.135 on two 12 mm plates). Without washers the two agree to 0.015. A load on a washer itself, round the head, levers it over the head's edge: on joint B the share grows from 0.08 to 0.48. Nobody loads a washer so.
  - *The pull* takes the plates as flat about their heel, and as they part the screw has more than that. On brackets meshed, plates of 10 to 20 mm, at an `entry` of a half or 1, and under a moment alone at any: up to 3% more at a pull of 0.6 of the most preload, up to 18% as the pull reaches it, and up to 28% just past it. A pull over the preload is past `separation`'s limit whatever the scatter, and at a scatter of 0.25 so is one over 0.6 of it; at a tighter scatter a pull nearer the preload passes `separation`, with the screw over its most by what's said here. At twice the preload the screw is within 13% of the pull, and at three times within 8. Where plates reach farther behind the screw than the heel it errs the other way: the pull is over the screw's force by up to a third, and by up to three quarters for thick ones. All of it is from a plane model, which CalculiX's brackets are to bear out before BJ.7.
  - *A plate of a diameter* under a load all round it at an `entry` of 0.5: from 0.7 of the preload the screw has more than the formula gives, by 0.04 of the preload at a load of 0.8 of it and 0.11 as the plates part. At an `entry` of 1, only as they part.
  - *A counterbore's web,* what's left under the head, isn't flagged however thin. Meshed, a 15 mm plate with 6.4 left, 0.64 of the diameter, put at most 0.013 more of the load on the screw than a whole one did; nothing thinner was tried.
  - *Slip* takes the plates to lose exactly the load. A small load far out on the plates eases the screw a little first, so they press with up to 0.04 of the preload less than slip takes.
  - *Tightening* grows both stresses with the preload, and isn't a bound: the same torque and top preload can come of a slippery head and a drier thread, 0.960 of yield on joint B where this gives 0.938.
- **What a missing number costs.** The fit, the preload, and tightening need no material. With a modulus missing, settling is 5% of the nominal, and the checks it touches say so, `settling_guessed`. Then the share is unknown, and `screw_proof`, `nut_proof`, and the pressures are null under a load whose `entry` × `axial`, or whose `moment`, is above 0, naming the body and the key; under any other the screw carries the preload's most, and they're given. With no `preload`, each check a load would have (all but `tightening` and `stripping`) is given with a null value, limit, and ratio, naming `preload`: `stripping` alone would read as a pass for a screw the load breaks. Such a check has no `assumes`.
- **A plate whose hole is as wide as the force has spread to** (a 15 mm hole under 2 mm of sheet and an M8's head) has none of itself under the force, and the cone has no value there. It's treated as a missing modulus is, naming the plate, and the read gives its hole and how wide the force comes to it. It isn't an error of the fit: the parts do bear on each other, and it's the formula that ends. The sheet bends over the hole, which nothing here checks, so it's in `not_judged`.

**4.5 Numbers.** On `libm` 0.2.16, as M7's expressions; no `powi`, no `mul_add`; sums from head to nut; each input one division from its integer. Results have 6 significant digits, and every comparison is made on the number as shown, so a ratio never reads 1 beside a warning. No strength number is ever stored.

**4.6 Expected values,** worked by hand in the study's section 3, by a script of ours, and by this design's reviewer from the formulas alone; all agree.

| | C: the example, M8 tapped | B: M10 × 40, 10.9, nut, two 12 mm steel plates 40 wide, 55 N·m |
|---|---|---|
| δb, δc, mm/N | 3.31543 × 10⁻⁶, 8.28330 × 10⁻⁷ | 3.49013 × 10⁻⁶, 6.06145 × 10⁻⁷ |
| φ | 0.199898 | 0.147975 |
| Nominal; least; most, N | 15,923; 11,942.2; 19,903.7 | 33,558; 25,168.5; 41,947.5 |
| Settling; cold; hot, N | 2,413.27; −1,148.71; +1,723.07 | 3,661.86; none |
| What's left; the screw's most, N | 8,380.24; 21,826.7 | 21,506.6; 42,539.4 |
| `tightening` | 640 / 665.928 = **0.961065** | 940 / 881.6 = 1.06624 |
| `screw_proof` | 21,233 / 21,826.7 = **0.972798** | 48,131.4 / 42,539.4 = 1.13145 |
| `nut_proof` | | 60,300 / 42,539.4 = 1.41751 |
| `stripping` | 45,119.9 / 29,286.8 = 1.54062 | |
| `head_pressure` | 250 / 158.803 = 1.57427 | 355 / 194.132 = 1.82865, and `nut_pressure` the same |
| `slip` | 957.036 / 300 = 3.19012 | 2,701.33 / 2,000 = 1.35066 |
| `separation` | 8,380.24 / 2,000 = 4.19012 | 21,506.6 / 8,000 = 2.68833 |

- C with no `temperatures`: 9,528.96 N left, 20,103.6 at most, `screw_proof` 1.05618, `separation` 4.76448, `slip` 3.76448. The usual torque and a warm day are together too much for this screw, and no single number says so.
- C by `force` 15,923 and no `thread_friction`: `tightening` 640 / 543.691 = 1.17714.
- C with no `temperatures` and the plates' modulus gone: 11,146.1 left. With `temperatures` given, nothing can be said of what's left, so separation and slip are null.
- B turned at the nut: a nominal of 34,012.5.

Neither load has a `moment`, so each pull is its load. B and C take one road through the arithmetic. The others, each from one of them with what's said changed (the first three, and the fourth's first figures, by both scripts; every δc by integrating along the cone too):

| | Expected |
|---|---|
| C, its plate 20 wide: a sleeve in the plate | δc 9.50331 × 10⁻⁷, φ 0.222781, 8,482.12 left |
| B, its plates 24 wide | δc 6.81405 × 10⁻⁷, φ 0.163346 |
| B, `thread_length` 32: a plain shank of 8 | δb 3.24667 × 10⁻⁶, φ 0.157325, settling 3,893.26 |
| C, no `shear`, at `under_10`, `10_to_40`, `40_to_160` | settling 2,051.28, 2,413.27, 3,137.25; left 8,742.23, 8,380.24, 7,656.26 |
| C, with its `shear`, at the last two | settling 3,016.58, 3,981.89; left 7,776.93, 6,811.62 |
| B, the screw 193,000 and 16.5 × 10⁻⁶, the nut 200,000, the plates and washers 11.5, warmed 60 K and cooled 40 K | δb 3.78831 × 10⁻⁶, φ 0.137934, cold +1,274.33, hot −1,911.50, 19,843.6 left, 43,773.6 most |
| B, the screw 193,000, the nut 200,000, the washers 205,000, the second plate 70,000 | δc 1.03277 × 10⁻⁶, φ 0.214219, settling 3,111.34 |
| C by `force` 3,000 with `axial` 5,000, no `temperatures` | nothing left; the screw's most 5,000; `separation` and `slip` 0 |
| An M8 in the example's base, 8.4 engaged; 2.5 engaged | strips at 24,422.7 N, 0.833914 of the screw's; at 0 |

## 5. Rebuild, fingerprint, and names

- **When.** After the timeline is built and before the model is published, in two passes over the unsuppressed joints in ID order: every screw's axis first, from the finished bodies' element maps, descriptions, and topology; then each joint's plates, seats, widths, and checks, since a width needs its neighbours' axes. A joint is never a step, never in a step's key, and never asks for a rebuild. `timeline` doesn't list it. It runs at the rebuild's generation, across the pool, and is dropped with it.
- **What the kernel measures** is two distances: the way from a clamped plate's hole to its edge (only for a joint with a `preload`), and, where an edge isn't a line or a circle, a seat's room and the tapped plate's `edge`. Asked one by one, a plate of 100 screws is some 10,000 requests, each reading the whole body, so BJ.2 adds one request that gives a list of faces their least distances to the rest of their body, capped as `describe`'s batch is.
- **What's kept** is each measure, by the body's key and the request itself: the numbers of the faces measured and of those left out. The wall alone wouldn't do, since a plate laid over a counterbore changes which faces count. It's in the model and in the rebuild cache. Half the way to a neighbour, and which plates are clamped, are worked out each time, since another joint's edit moves them. The rest is arithmetic. So `check` and the read ask no worker.
- **The fingerprint** is `screws`, `grip`, and `engagement`, or `protrusion` past a nut, the last two each least and greatest over the screws. It catches the quiet case: a plate grows, the screw still holds enough, and only the diff shows it holds less. No strength is in it, so a corrected formula drifts nothing.
- **Its reach.** An edit reaches a joint when it adds or unsuppresses it, or changes its `holes`, `screw`, `head_washer`, or `end`; or when it adds, removes, suppresses, re-links, or reaches a feature (a sketch's point moved reaches its hole) in the chains of the bodies its walls are in, as they were before the edit or are after it. Before, too: a spotface under the head taken out leaves nothing behind that changed. `preload`, `loads`, `temperatures`, and a hole's `thread` reach nothing, as a `material` doesn't. What it reaches is written again; a change it doesn't reach is `drift`. `fingerprint_missing` applies.
- **Merges,** tried with git on canonical text. One branch adds the joint and another thickens the cover: it merges clean, and the joint, which that branch never saw, is `drift` or too short, and `check` says which. `fmt` writes the first; the second wants a longer screw. Two conflicts to expect: a first joint beside a feature appended at the timeline's end, where the last feature or the new one is on one line; and a `preload` changed on one branch with a `fingerprint` rewritten on the other, when no `loads` or `temperatures` is written between them. Both changes are taken by hand, then `fmt`. A merge that leaves `engagement` stored on a joint that now ends in a nut is `drift`, not a file refused.
- **No naming scheme.** A joint stores walls by the names they have. A screw is named, in reads and errors, by data: `{"joint": "k0000001", "screw": "<its head-side wall's name>", "item": "screw"}`, `item` one of `screw`, `head_washer`, `nut_washer`, `nut`. Its faces have no names until a document stores one. A joint's `walls` are names a document stores, so whatever reads or rewrites those covers them.

## 6. Commands and tools

**6.1 Edits are the ones there are.**

- **`set_field`** takes a joint's ID as its `feature`. Two things are widened for it, for every feature too: a member an object may leave out (`preload.thread_friction`, `end.washer`, `screw.standard`) is added by its path and removed by null, wherever it sits; and `preload.type` or `end.type` alone is refused as `extent.type` is.
- **A longer screw is one edit.** `set_field` on `screw`, `head_washer`, `end`, or `end.washer` reads hardware as the adder does: by its row's keys alone it's filled whole, and `after` shows it. `{"standard": "ISO 4762", "class": "8.8", "thread": {"diameter": 8, "pitch": 1.25}, "length": 30}` is all it takes. It fills rows only, so an `end` given whole gives its least length. `screw.length` alone, refused under its `thread_length`, suggests this.
- **What reads a document's names and expressions covers a joint's:** the sketch edits, which list the features whose stored names they touch (`sketch_split` and its like), and `parameters`' `readers`, `rename_parameter`, and `remove_parameter`. Else a parameter a joint reads couldn't be renamed.
- **`remove_feature`** takes a joint out and answers with it, as `add_bolted_joint` takes it back. A joint is a child of every feature its `holes` names and of each wall's maker, so removing one of those is refused, naming the joint.
- **`suppress_feature`** on a hole takes its joints with it. Unsuppressing a joint unsuppresses the holes it needs, as a feature's inputs are; unsuppressing a hole leaves the joint suppressed. `move_feature` refuses a joint.
- **Undo** steps: *Add joint Cover screws*, *Set Cover screws' screw*. A state is rebuilt today from its head, its features, and a fixed ending (`write::assemble`); the joints join it, or an undo would lose them. `outline`, `text`, and `diff` have joints after the features:

  ```
  joints
    k0000001 "Cover screws" bolted holes h0000001, h0000002, screw ISO 4762 M8 × 25 8.8, … | screws 2, grip 11.6, engagement 13.4
  ```

**6.2 `add_bolted_joint`** takes `session`, `revision`, `joint`, and `drilling`.

- **`joint`** is as the document writes it, less its fingerprint, so what `remove_feature` gave goes straight back, with its `type`, `v`, and `suppressed`. A key left out, or null as `add_feature` takes it, is left out, but for `id`, `end.least_engagement`, `end.least_protrusion`, and, with two entries, a load's `on`, which are filled.
- **A row's keys fill the row.** A screw by `standard`, `class`, `thread`, and `length`; a nut by `standard` and `class`; a washer by `standard` and `class`; the nut's and washers' sizes by the screw's thread. A row is copied whole, never merged: with any other key no row is read, and what 1.3 requires must be there. No such row is refused, with the nearest as candidates.
- **The least lengths filled:** in a tapped hole 1.5 diameters, said to be a rule of thumb (`one_and_a_half_diameters`), 12 for the example's M8; past a nut two pitches (`two_pitches`), [5020b]'s for locking nuts. Rounded up to 0.1 mm, and given unrounded beside it. `stripping` says whether that's enough, where the shear strengths are known: an M8 12.9 in the example's aluminium wants more.
- **A load's `on` is filled only where `holes` has two entries,** since there's one pair (`outermost`). With three or more, one left out is refused, asking which two (1.6): filled with the outer two, a thin bracket between two blocks would be judged as the blocks. `moment` is never filled: only the user can say it.
- **It never refuses a joint for its fit:** once the gate takes it, it's added, failing if it fails.
- **M8's `add_joint` refuses `bolted`** and names this tool, so one tool adds the type in both documents.

**6.3 Drilling.** An entry may be `{"drill": "<a body's last feature>", "reversed": true}` instead, and then `drilling` is required: `sketch`, a sketch that's there, whose points are the holes; `fit`, `fine`, `medium`, or `coarse`; and `tapped_extent`, the tapped hole's `extent` less `reversed`, when the end is tapped and its plate drilled.

- It writes one `hole` a plate, ISO 273's size at that fit, and ISO 2306's drill with its `thread` in the last where it's tapped, then the joint: one edit, one undo step, refused whole. A thread with no row in either is refused at `drilling.fit`: drill it, and list the holes.
- **`reversed` is a hole's own,** and required. The recipe is in the tool's description: sketch on the last plate's face the others sit on; `false` for that plate, `true` for each above. The command reads the text alone, and the model may be behind, so it doesn't guess. A wrong one is loud: a hole that changes nothing fails.
- The reply lists the holes, and each number filled with its row or its rule:

  ```json
  {"joint": "k0000001", "holes": ["h0000001", "h0000002"], "filled": [{"field": "end.least_engagement", "value": 12, "rule": "one_and_a_half_diameters", "unrounded": 12}, {"field": "loads.0.on", "value": [0, 1], "rule": "outermost"}, {"field": "screw", "row": "ISO 4762 M8 × 25, 8.8"}]}
  ```

**6.4 `bolted_joint`** reads it, from the current model or the published. The first hundred screws are listed, in `elements`' order, which has the rest of their names, and one is given in full, whichever is named, or the nearest a limit. For the example, with its second screw and its other checks cut short:

```json
{
  "joint": "k0000001", "name": "Cover screws",
  "screws_total": 2,
  "screws": [
    {"name": "h0000001.hole.Face(G wall s0000001.sketch.Vertex.e0000001)", "seat": [15, 20, 30], "direction": [0, 0, -1], "grip": 11.6, "engagement": 13.4, "protrusion": null, "least": {"check": "tightening", "load": null, "ratio": 0.961065}, "not_worked": 0}
  ],
  "shortest_standard_length": 25,
  "screw": {
    "name": "h0000001.hole.Face(G wall s0000001.sketch.Vertex.e0000001)",
    "plates": [
      {"wall": "h0000001.hole.Face(G wall s0000001.sketch.Vertex.e0000001)", "body": "h0000001", "material": "a6082t05", "start": 1.6, "end": 11.6, "thickness": 10, "diameter": 9, "fit": "medium", "width": 30, "width_from": "b0000001.box.Face1"},
      {"wall": "h0000002.hole.Face(G wall s0000001.sketch.Vertex.e0000001)", "body": "h0000002", "material": "a6082t05", "start": 11.6, "end": 27.6, "thickness": 16, "diameter": 6.8, "fit": "tap_drill", "width": 30, "width_from": "b0000002.box.Face1"}
    ],
    "width": 30, "width_past_checked": false, "edge": 15,
    "preload": {"nominal": 15923, "least": 11942.2, "most": 19903.7, "settling": 2413.27, "cold": -1148.71, "hot": 1723.07, "left": 8380.24},
    "loads": [{"name": "lifting", "axial": 2000, "shear": 300, "axial_in_all": 4000, "shear_in_all": 600, "moment": 0, "entry": 0.5, "on": [0, 1], "heel": 15, "pull": 2000, "screw_most": 21826.7, "may_pry": []}],
    "checks": [
      {"check": "tightening", "load": null, "value": 665.928, "limit": 640, "ratio": 0.961065, "from": "joint", "assumes": []},
      {"check": "screw_proof", "load": "lifting", "value": 21826.7, "limit": 21233, "ratio": 0.972798, "from": "joint", "assumes": ["no_moment", "plates_flat"]}
    ],
    "screw_stiffness": 301620, "plates_stiffness": 1207250, "load_share": 0.199898
  },
  "not_judged": ["bending", "fatigue", "hot_strength", "inner_pressure", "prying", "shear_past_slip", "thread_tolerance", "washer_pressure"],
  "problems": []
}
```

- `plates` are in `holes`' order. `fit` is which of the present thread's rows the hole's diameter is exactly, or null: a label for a reader, read by no check.
- **`least` is the lowest ratio there is, and `not_worked` beside it is how many of that screw's checks are null for want of a number,** a modulus, a strength, or the `preload`. With any, `least` isn't the screw's worst, only the worst that's known. The brief form has both too.
- **The screw's force comes first and its share last.** The share is what the plates' stiffness gives for a load under the head and nut. The same joint gives less or more by where the load comes in and how big it is, so it's never the answer by itself.
- `may_pry` is `[{"wall": "<name>", "bends_from": 3355.8}]`, in `holes`' order: each plate that may bend, and the pull it's taken to bend from.
- `from` is `joint` for its own `loads`; a study's, later.
- **`joint: null`** gives every joint in brief, and `hardware`: each distinct item with its designation, count, and mass, two items under one designation with different numbers in two lines. So there's no `bill_of_materials`.
- A joint that doesn't fit is answered too, null where it has no number, its errors in `problems`.

**6.5 The tables** are the materials design's `library`: `screws`, `nuts`, `washers`, and `classes`, each row shaped as this document takes it. First, M5 to M12 coarse: ISO 4762, ISO 4032, ISO 7089, and ISO 898's classes 8.8, 10.9, and 12.9 with their nuts. **Every value has two public readings,** as a material's; a value two sources don't agree on is left out. Found so far: the washers, ISO 4762's heads, the three classes, and class 8 and 10 nuts' proof loads agree ([the toolbox](https://www.engineeringtoolbox.com/metric-nut-proof-load-d_2029.html), [Boltport](https://boltport.com/specifications/iso-898-2/)); hex nuts' bearing diameters mostly don't, and of `thread_length` only half is found: the thread of a screw too long to be threaded to the head is 22, 24, 28, 32, and 36 mm, M5 to M12, in two ([Westfield](https://www.westfieldfasteners.co.uk/Standards/ScrewBolt_SHCap_M.html), [Fuller](https://fullerfasteners.com/tech/iso-4762-12474-specifications-hex-socket-cap-screws/)), but no two we could read say how long that is. A row without its `thread_length` is refused by name, asking for the number. No row has a shear strength, since no source guarantees one, so `stripping` waits for someone to type it.

**6.6 The tools' bytes,** name, description, and input schema, as the tool ruling counts them, from drafts:

| | Bytes | |
|---|---|---|
| `add_bolted_joint` | 4,070 | of 4,096; its description 873 characters of 1,024 |
| `bolted_joint` | 1,983 | its description 738 characters |
| `hardware` on `render`, `meshes`, `export` | 351 | 117 each |
| `thread` on `add_feature`'s hole | 443 | |
| Words in `set_field`, `remove_feature`, and `library` | 150 | not drafted |
| **In all** | **6,997** | of 8,000 |

- **`add_bolted_joint` fits only because it's loose.** Its `joint` lists the keys a first call wants and takes the rest as the document has them; hardware by its row's keys, and a load's keys, are said in words; the every-number forms, `temperatures`, a load's `on`, and `note` are only in `schema`. The gate checks them all. That bends the tool ruling's "each input schema complete", so it's marked for veto.
- **It leaves out the two sentences the other edits repeat,** on transactions and on reading `current`, which would make its description 1,225 characters: the server's instructions say both.
- **It has 26 bytes left. If it grows,** cut in this order: `loads`, which `set_field` can set after; then the drilling, to a tool of its own, which would want more than what's left. The entries, the row's keys, `end`, and `revision` stay. An assembly's `instance` is some 130 bytes more, so the first cut is made then.
- **`render`, `meshes`, and `add_feature`** are held at their own bytes by the ruling, so each asks for its by name.
- **In the server's `instructions`:** "Join plates with screws by add_bolted_joint, which can drill them; bolted_joint says whether the screws fit and what they hold. A thicker plate can leave a screw too short: read it again." (187 characters.)
- **Once** M7.5's tools and the first trim have merged (#774, #828): the list is 171,186 bytes of a ceiling of 172,000 ([m4.9-mcp.md](m4.9-mcp.md), *Size*), so this raises the ceiling by its own bytes, to 180,000 at most without the maintainer.

## 7. The two costs the study flagged

**7.1 A tapped hole that gets shallower as the plate above grows.** A hole's depth is measured from its sketch's plane, so one sketch on top of both plates gives the lower hole less thread for every millimetre the upper one grows.

- **Now: draw where the plates meet.** One sketch on the tapped plate's own face, the tapped hole down from it, and each plate above `through_all` with `reversed: true`. The upper plate can then grow and the lower hole doesn't move. That's what the command's recipe gives, and it needs nothing new. It hasn't been run yet; BJ.2 pins it on two documents: this one, the cover from 10 to 15, the base at 46,788.400338 mm³ before and after and the cover from 22,727.654975 to 34,091.482463; and docs/ports/bodies.md's plates (#788), 35,078.934827 below, and 27,273.185970 above at 12.
- **What that can't do** is a counterbore in the clamped plate over a tapped hole, since a head cut starts at the sketch's plane too. The command draws no head cut, and a head cut by hand in the upper plate wants its own sketch on top.
- **Later: `start` on a hole,** a step of its own with docs/ports/hole.md extended first. Optional, after `sketch`; left out, the sketch's plane, so no hole changes. Its value is a draft's `neutral`: a planar face by name, an origin plane, or a plane's ID, parallel to the sketch's plane. The depth, head, and drill point count from it. FreeCAD's main has the behaviour (`f394f1b669`, `StartType` *Reference*).
- **The command never writes `"=top_t + 12"`.** By hand it's allowed, and `least_engagement` says when it goes stale.

**7.2 Holes in two files.** An edit across two parts' files can't be saved as one: no file system writes two files at once, and a rollback of one would leave the other drilled.

- **Now: join only.** An assembly's joint names holes its parts already have. Each part's file holds its own holes, as it must to be printed or milled alone.
- **After M8, a command across open sessions,** its own design: every edit checked against its own document before any is applied; each session already in a transaction, and none committed by the command; the reply naming every feature written in every file. It works on files already open, so it needs no rule of its own for naming one; every document names files by one rule (Fable, 2026-12-24, the import plan's I4). The unit that lands together is the git commit.
- **Never** an atomic save of several files, nor an assembly that cuts its parts.

## 8. The hardware shown

- **`render`, `meshes`, and `export` gain a required `hardware`,** true or false, and `meshes`, `mass_properties`, and `export` a `hardware` list beside the bodies, never among them, each item by section 5's data; `meshes` gives each distinct item's mesh once, with its places. `silico export` gains `--hardware`. A 3MF with `hardware: true` is refused in words. STEP gives each item as a product of its own where it stands, named by its designation.
- **The shapes** are built by the kernel from the file's numbers: a cylinder d across and a head, a ring, a hexagon with a hole. No thread, no socket.
- **The mass** is worked from the numbers, not the shape: shank at d, thread at its pitch diameter d2, head as drawn; a nut's hexagon less d2. The read says the socket and the thread's form aren't counted. By hand, at 7,850 kg/m³: the example's M8 × 25 is 16.2995 g and its washer 1.8293; B's M10 × 40, with a head 16 across and 10 high, 35.8735, its nut 10.4001, its washers 3.5728 each.
- **`interference`** (the read docs/ports/bodies.md plans, #788) lists a screw against its own tapped plate and marks it as thread. The M8 in the example shares π(4² − 3.4²)·13.4 = 186.912197 mm³ with the base.

## 9. In an assembly, and in a simulation

**In an assembly,** after M8, the same object. The plan's solvers know joints between two bodies: given four screws hole by hole, they'd have 16 equations for 6 freedoms, and drop a mismatch in silence or fail (#787, #795). So:

- Each entry gains `instance`, the chain of IDs that finds the part, so a joint never names a file. Entries all in one instance are refused, pointing to the part's own file. A part's own joints come with each of its instances.
- **The core turns the whole joint into one rigid hold before a solver sees it,** as `fixed` is, whatever its screws or plates. Then, with the parts placed, it checks every hole of the pattern itself, by section 2, and names each that doesn't line up.
- Which holes place the parts is stored, since position can't say it before they're placed: `locate`, required there and refused in a part: `{"screw": [<a wall a plate>], "turn": {"type": "screw", "walls": [<a wall a plate>]}}`, or `"turn": {"type": "axes", "axes": ["+x", "-y"]}` for a single screw. A frame's z is the screw's axis, its origin where that crosses the faces that meet, its x toward the turn.
- A joint that doesn't fit still holds. One whose `locate` is gone is left out of the solve, and says so.

**In a simulation,** the levels of the study's section 5, each shipped once it gives a known answer:

| Level | What | Ships when |
|---|---|---|
| 0 | Section 4, on typed loads | this design |
| 1 | One body held at its holes, each reaction read into section 4 | a hand-worked split |
| 2 | Bodies tied round each screw | the study's row 19: 2,573.9 N on a stiff plate |
| 4 | Solid screws, contact, preload | the study's appendix, 35,003.33 N; and B meshed, by where its load comes in: the study's *Joints meshed* |

Each gives the moment at a screw beside its forces, so what it finds is a load as section 1.2 has it, whole. Level 3, screws of beams, is skipped. The plates touch and aren't glued, because the joint says so. **A result gives the screw's force first, and the share it took of the load second.** CalculiX's joint B, its load on the washers round the head, gives a share from 0.08 at 8,000 N to 0.48 at 36,000 with nothing wrong anywhere, so a share alone says neither how loaded the screw is nor how good the mesh.

## 10. Tests

FreeCAD has no bolted joint, so there's no oracle but the published joints and hand work. Each expected value is from the source beside it, not from the code.

| What | Expected | From |
|---|---|---|
| Joint A, what this arithmetic shares with it: δb, tan φ, δc, φ, the heat, the thread's areas, the forces that strip it | the study's section 3: 3.0689 × 10⁻⁶, 0.4516, 1.1289 × 10⁻⁶, 0.2689, +179.6 and −105.3 N, 49.48 mm², 16.8 and 14.1 kN. Not its tightening stress (its section has yielded whole) nor its margins (they carry factors) | [ecss] 7.14, 9.5.1 |
| Joints B and C whole, and each row of 4.6's second table | section 4.6 | by hand, by two scripts |
| Two 12 mm plates under B's M10, `edge` 20, `axial` 2,000: `moment` 0; 36; 72; and 48 with `edge` 12 | a pull of 2,000 to the bit; 4,000; 6,000; 6,000 | section 4.2, by hand |
| The same: a first plate of 4, 24 N·m; 12, 4, and 12, `on` the outer two, 36; one plate over a tapped wall 4 long, 24 | 6,000; 4,000; 6,000 | section 4.2 |
| **A shelf:** B's `shear` of 2,000 N alone, hung 200 mm out: `moment` 400 | a pull of 400,000 / 18 = 22,222.2; `separation` 0.967799, so `joint_past_limit`; the screw's most 45,235.8 and `screw_proof` 1.06401, at any `entry`; `slip` 2.15066 | statics, and B's 21,506.646 left |
| The same with `moment` 0 | `separation` null, and `no_moment` on each check but slip | section 4.4 |
| Two M10s side by side, 16,000 N hung 36 in front of both: each 8,000 and 288 N·m | a pull of 24,000, `separation` 0.89611 | statics |
| B, its load 18 to one side: 144 N·m | the screw's most 43,723.2, `screw_proof` 1.10082, `separation` 1.34417, `slip` as it was | section 4.2 |
| By `force` 3,000, 5,000 N and 90 N·m on two of 12 | the screw's most 10,000, the pull | section 4.2 |
| The example; its base 19 thick; a cover 60 wide on a tapped post 16 wide | `edge` 15; 15; 8, its `width` 16 | section 4.3 |
| Two 4 mm plates under B's M10 by `force` 33,558, `axial` 3,355.801; 3,355.81. Two of 10 under 40,000. A tapped one of 4 | not flagged, the ratio reading 1; both flagged, from 3,355.8, and so with a modulus left out; not flagged; not flagged | section 4.4 |
| 12, 4, and 12 under 12,000, `on` the outer two; the last two. 6.4 left under a head sunk 3.6; 3.599999 | not flagged; the 4 flagged; not; flagged | section 4.4 |
| Two 10 mm plates under B's M10 and washers, `edge` 20, at 42,000 N ± 5%, 2,000 N across and 495 N·m, at an `entry` of 0, a half, and 1 | a pull of 33,000; the screw's most 49,210.0 and `screw_proof` 0.978081 at each | section 4.2 |
| Every check's `assumes`, under a load along the screw, across it, and either with a `moment`; with a modulus left out; `tightening` and `stripping` | section 4.4's | section 4.4 |
| C with no `preload`, under 100,000 N; and with no loads | `stripping` 1.54062, then `screw_proof`, `separation`, `slip`, and `head_pressure`, null, naming `preload`; `stripping` alone | section 4.4 |
| `not_judged`: C, and used up to 20 °C, and with no temperatures; B; steel, plastic, and steel under one nut | `hot_strength` and `inner_pressure`; without `hot_strength`; `temperature` for it; neither; `inner_pressure` | section 4.4 |
| A load with no `moment`; with no `on`, two entries and three; `on` `[1, 0]`, `[1, 1]`, `[0]` | refused; filled by the command, refused; refused | section 1.6 |
| Shigley's stiffness of the plates beside this one, on A, B, and C; [wileman]'s on A | 1.073, 1.076, and 1.081 times; 0.929 | their formulas, in the test |
| Two screws 20 apart in a plate 60 wide; two joints whose axes cross in a bracket, two in line in separate stacks, and two in line in a channel's ears | width 20; the plates' edges alone | section 4.3 |
| M5 × 0.8, 8.8, and its nut, by `force` 6,169.41 (75% of proof), two 2 mm plates 20 wide with 5.5 holes, washers 1 thick on 5.3, bearing 6.9, `scatter` 0.25, `40_to_160`, a load with `shear` or none | nothing left, where the sum gives −525.26 N; `joint_past_limit`, with no loads too | section 4.2 |
| A ratio that shows as 1; one that shows as 0.999999 | no warning; one | section 3 |
| Each strength, modulus, and expansion left out in turn | null for what reads it, naming the key; every other number unmoved, but where a modulus goes, settling at 5% and what follows from it | section 4.4 |
| The example built and read | 2 screws, grip 11.6, engaged 13.4, the volumes of 7.1, C's checks | by hand |
| The base 10 thick, its hole tapped through | 10 engaged of 12; no longer screw named | section 3 |
| The cover from 10 to 15 | too short, 8.4 of 12, an M8 × 30 named; that edit fits, 13.4 | by hand |
| B's plates from 12 to 15 | 2.4 short, a 50 named | by hand |
| Eight holes over four | refused, the four pairs its candidates; those four listed, 4 screws | section 2 |
| Axes 0.499999, 0.5, and 0.500001 mm off, ⌀9 over a tapped M8; the same turned 30° in the plane | taken, taken, refused | section 2.2 |
| Three ⌀9 plates, their axes the corners of a triangle 0.9 a side, M8 | refused, though each pair allows 1: the corners are 0.519615 from its middle | 0.9/√3 |
| A deburred rim where plates meet; a counterbore facing one; a round plate on its hole's own axis; a slot | grip unchanged for two; the round plate's edge is not its hole's; the slot refused | section 2.3 |
| Plates 0, 1, and 2 nm apart | taken, taken, refused with 0.000002 mm | section 2.3 |
| `least_engagement` 27.1, grip 1.6 + 21.3, a 50 mm screw | fits | exactly 27.1, where floats give 27.099999999999998 |
| A pocket cut last, under a head | no seat, on the joint alone; every body still built | section 1.1 |
| Setting `screw` to an M10 | three errors, each suggestion applied in turn until it fits | section 3 |
| On a kernel that counts calls: a torque changed; a screw added to another joint in the plate, 20 from one here | no call; the width 20 | section 5 |
| A spotface under the head taken out; suppressed; the cover thickened; the base's material changed; a fingerprint edited by hand | the joint's written again in the first three; untouched; `drift` | section 5 |
| A pocket under the head that fails to build | the joint blocked on it, its fingerprint not written | section 3 |
| An import's holes, listed by `walls` | paired and stacked as a hole's | section 2.3 |
| A hole suppressed; removed; its sketch removed | the joint suppressed with it; refused, naming the joint; refused, naming the holes | section 6.1 |
| Every document in `tests/golden/`; `remove_feature`'s reply given back, from a library screw, a special, and a suppressed joint; undo and redo across a joint; a parameter a load reads, renamed | byte for byte, but for the name | sections 1, 6 |
| Section 5's merges, by git, the appended feature on one line and on several | clean, then `drift`; the two conflicts; clean where it's on several | section 5 |
| A hundred screws in a plate | the measure's time in its pull request, beside the rebuild's | section 5 |
| Generated joints, each result's bits | the same on macOS ARM and Linux x86 | invariant 5 |
| Each refusal of sections 1.6 and 3 | its words and path | those sections |
| **Done:** an agent, given only `silico serve` | models two plates, drills and joins them, thickens the cover, reads which screw fits, sets it, and exports the plates | recorded, as the bracket is |

## 11. Protected changes

Listed, and **not made** here. Each lands with its step, approved there.

1. `document-schema.json`: `joints`, the bolted joint and its objects, a hole's `thread`; later a hole's `start`.
2. `warning-codes.txt`: `joint_past_limit` and `joint_may_pry`, appended (`library_differs` is the materials design's).
3. `commands/`: `add_bolted_joint` and `bolted_joint`, new; `add_feature` (`thread`); `render`, `meshes`, `export`, and `mass_properties` (`hardware`); the sketch edits and the parameters' commands, where they list who names or reads what; `set_field`, `remove_feature`, `suppress_feature`, `move_feature`, `outline`, `diff`, `check`, and `version` (its limits: `joints` 1,000, a joint's screws 1,000).
4. `tools.json`: the two tools and the widened four.
5. `tests/golden/`: a joint judged on fit alone, then section 1's document whole, in canonical form; and `tests/determinism/joint-reference.json`, new.
6. **ARCHITECTURE.md:** invariants 6 and 7 as section 1.1 words them, and `joint-reference.json` in invariant 5's list of references, **which all need Trevin's agreement** (CLAUDE.md's protected list gains the file with its step); a sentence in *Document model*, and one in *Cache*, for a measure that's no kernel step's.

## 12. Steps

Each is one pull request, on two bodies in one part.

| Step | What | Waits for | Done when |
|---|---|---|---|
| **BJ.1** The arithmetic | Section 4 as a module of the core with no document in it, and its reference | nothing | Section 4.6; joint A; section 10's rows on moments and thin plates |
| **BJ.2** The stack | From walls to screws, plates, seats, widths, edges, how far each seat is sunk, and how long a tapped wall is, on the real kernel, with no format; the request that gives a list of faces their distances | nothing | Section 10's rows on holes and edges; section 7.1's volumes. The import's row lands with the import's step or this one, whichever is second |
| **BJ.3** A tapped hole | `thread` on `hole` | M7.5 and the tool list's first trim, for its 443 bytes | A golden hole; every other unchanged |
| **BJ.4** The tables | Screws, nuts, washers, and classes in `library` | QM.4, and QM.5, which waits for the first field that holds a force: a nut's `proof_load` | Every value's two sources in its test |
| **BJ.5** The joint in the document | `joints`, fit only, its `fingerprint` carried as stored: read, written, gated, edited, undone, merged | Trevin's word on invariants 6 and 7; BJ.3, BJ.4, QM.1 | Every golden unchanged; an edit of each kind; undo |
| **BJ.6** The joint rebuilt | Fit, its errors, the fingerprint; `add_bolted_joint` joining holes that are there, its `drilling` null until BJ.8, and `bolted_joint` without checks | BJ.2, BJ.5 | The fit-only golden, with its fingerprint; an agent joins two plates, thickens one, and is told the length that fits |
| **BJ.7** Strength | `preload`, `loads`, `temperatures`, the checks, `joint_past_limit`, `joint_may_pry`; the golden whole | BJ.1, BJ.6, and QM.2; and the heel's 1.5 and the thin plate's 5 borne out by CalculiX, on brackets loaded at one side, one tipped by a moment alone, and a counterbored plate, its web thick and thin | Section 4.6 through the command |
| **BJ.8** Drilling | `drilling`, and the done test | BJ.6 | Section 10's last row |
| **BJ.9** The hardware | Shapes, `hardware`, masses, STEP | BJ.6, QM.3 | Section 8's masses; the STEP read back by FreeCAD |

QM.1 to QM.5 are the materials design's. BJ.1 and BJ.2 may start now. Between BJ.5 and BJ.6 a document could hold a joint that nothing judges, so BJ.5 merges only once BJ.6 is ready to follow. After BJ.9, each its own: a hole's `start`; hex and countersunk screws, M3 to M24, inch; the threads marked in `interference`, once that read is built; the app, once its prototype is approved; assemblies, after M8; the simulation's levels.

## 13. Decided, and how to undo it

**Awaiting Trevin,** each recommended:

| | If he says otherwise |
|---|---|
| **1. A joint joins holes; one command drills and joins** | Owning them: the command already writes the holes, so they'd be marked as the joint's and edited through it. Before the first release `fmt` can convert a joint whose entries name a `hole`; one that names walls, or a pattern, has no hole of its own to own, and stays as it is |
| **2. A screw never changes length by itself** | A command that rewrites `screw` to the shortest that fits and lists what it changed, as `rewired` does; no file changes. A `length` that says "shortest" would make a rebuild read the tables, which nothing here does |
| **3. Screws aren't bodies** | `hardware` could default to in, in the app, any day. As bodies they'd need names and a rule for what one feature makes (D2), a format change |

After the first release, D5 asks for a new format version for any key or word an older Silico would refuse, additions among them. So *an addition* below is free until then, and a version after.

**By Fable on 2026-12-24,** in eleven sets on the study's options, this draft, the joints meshed, and what a passing joint left unsaid, the maintainer's veto open on each. The rulings are in the decisions log whole (sets C to H, and five on how a load acts and what its checks say).

| Choice | Undone by |
|---|---|
| **1.1:** `joints` beside `features`; invariants 6 and 7 | before the first release, `fmt` puts each at the timeline's end; after it, a version |
| **1.2:** `end` and `preload` as objects with a `type`; loads on one screw | `fmt`; a load on the whole joint is an addition |
| **1.2:** a load's `moment`, required, and its `on` | `fmt`, before release. Without `moment`, `axial` is the pull on the axis, its lever is the user's to work, and every check says `no_moment`; without `on`, only the outer plates are flagged and the heel is the thinner of those. Each leaves a known unsafe case to words |
| **1.3:** the numbers stored beside the designation; the key names; a nut's `proof_load` | a designation-only form is an addition; names by `fmt` |
| **1.4:** `thread` on a hole | `fmt`, before release |
| **1.5:** no expression in `thread` or `length` | widened any day |
| **1.6:** no fit in the gate | a rule can leave the gate any day; one can't enter it without refusing files |
| **2:** the entries' two forms | `fmt`, before release |
| **2:** no unpaired hole; no skip list; 1 nm; the walk to the plate's face | a refusal is loosened any day; a change to the walk moves stored grips, and `fmt` writes them again |
| **3:** a size told, not rewritten; no error code; two warnings | a rewrite is an addition; a code can't be taken back |
| **4.1:** every number given; `turned`; the roughness words | optional later is free; `fmt` for the words |
| **4.2, 4.3:** VDI's cone; the count for settling; the width and its 8/3 | free: nothing is stored. After `joint-reference.json`, the maintainer approves |
| **4.2, 4.4:** the pull and its heel; the thin plate's line; the limits only told | free: nothing is stored, and the 1.5 and the 5 move with the runs |
| **4.4:** the checks' names; ratio as limit over value; no verdict; `assumes` | free until the read ships |
| **5:** the fingerprint; no naming scheme | `fmt` drops it; a scheme comes with the first stored name |
| **6:** two tools; rows filled by `set_field` too; loose hardware in the tool's schema | free before the first release |
| **7:** the sketch where plates meet; `start` later; no edit of two files | `start` before it ships |
| **9:** `locate`; the levels | before M8's joints ship |

**This note's own, where writing or review found a ruling short,** each free to turn round before the first release:

- A washer has no `yield_strength` (set F listed one): nothing would read it and no source gives one. `not_judged` has `washer_pressure`. A washer's row wants its `class` too, since ISO 7089 has two.
- `least_engagement` is filled by the rule of thumb alone. Set D filled it from the shear strengths where both are known; at the thread's nominal size that's a quarter short.
- The neighbour that narrows a width is one through the same plate on a parallel axis (set H said the nearest): two joints whose axes cross in a bracket would otherwise leave each other nothing.
- The fingerprint says `engagement` or `protrusion`, not set D's `thread`, which is an object everywhere else.
- The read lists the first hundred screws, not every one (set F): a thousand are four times what a client shows.
- `add_bolted_joint` and `bolted_joint` arrive with the rebuild (BJ.6), not before it.

**Hardest to undo:** `joints` in a part, `end` and `preload`, the hardware's key names, a hole's `thread`, the entries, and `turned`. **Fable is least sure of** a size told and not rewritten; the walk to a plate's face, not yet tried on the kernel; the nanodegree test once an assembly's poses are solved; `width_past_checked`, true of most lone screws in wide plates; `stripping` as the screw's breaking load against the thread's; `on` by place; and the 1.5 and the 5, which rest on two small models of our own until CalculiX has run.

**Left open:** a group's load split by statics; prying worked and not only flagged; a load on the head or the nut itself; a thread's tolerance, for `stripping`; a measured settling, typed; a thread shorter than its hole; a dowel or a shoulder screw; bolts to ground; the 1,000 in both caps, taken from patterns; and what `interference` marks beyond a thread.
