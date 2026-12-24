# Design: bolted joints

**Status: a design, for review. It changes the document's format, so every choice marked FORMAT is for the maintainer's veto;** Fable decided them on 2026-12-24 (section 13). Nothing here is built, and nothing here is in the app: its dialogs wait for a prototype the maintainer approves.

A bolted joint is one thing: it says which holes a screw goes through and which screw it is. From that come the fit, the grip, the preload, the strength numbers, the screws you see and buy, and later the hold in an assembly and the preloaded screw in a simulation. The evidence and the options are in docs/study/bolted-joints.md (#786, *the study*); this says what's built.

**Three answers are recommended, awaiting Trevin,** since they say what *native* means. The design goes ahead on them, and section 13 says how to turn each round:

1. **A joint joins holes that stand on their own,** and one command drills and joins. It doesn't own its holes.
2. **A screw never changes length by itself.** The joint fails and names the length that fits.
3. **Screws aren't bodies.** They're seen, weighed, counted, and exported on request, apart from the part's bodies.

It stands on docs/design/quantities-and-materials.md (#794, *the materials design*) for forces, stresses, and a body's material. *M7.0* is docs/design/m7.0-parameters.md; *D6* and its like are docs/design/m2.1-document-format.md's; *the tool ruling* is Fable's of 2026-12-24 on the MCP tool list; [ecss], [5020b], and [wileman] are the study's sources.

## 1. In the document (FORMAT)

A 60 × 40 × 10 cover on a 60 × 40 × 20 base, both aluminium, two M8 screws tapped into the base. This document is the design's running example and its done test:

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
      "loads": [{"name": "lifting", "axial": 2000, "shear": 300, "entry": 0.5}],
      "temperatures": {"assembly": 20, "least": -20, "most": 80},
      "fingerprint": {"screws": 2, "grip": [11.6, 11.6], "thread": [13.4, 13.4]}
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
- **Two invariants of ARCHITECTURE.md gain a clause, the maintainer's to agree:** 6, that the file stores the timeline *and the joints that stand beside it*; 7, that *a joint is not a feature: it reads finished bodies and makes none*.

**1.2 A joint's keys:**

| Key | | |
|---|---|---|
| `holes` | required | 2 to 10 entries, one a plate, from the head to the nut or the tapped plate (section 2) |
| `screw` | required | below |
| `head_washer` | optional | below |
| `end` | required | `tapped`, with `least_engagement`; or `nut`, with the nut, `least_protrusion`, and an optional `washer`. The least lengths are what the design asks for: thread in the plate, or past the nut |
| `preload` | optional | whole or not at all (section 4). Without it the joint is judged on fit alone |
| `loads` | optional | at most 100, each on **one screw**: `name` (unlike the others'), `axial` (N, 0 or more, along the screw, pulling the plates apart), `shear` (N, 0 or more, across it), `entry` (0 to 1: how far into the plates the axial load comes in, the study's n) |
| `temperatures` | optional | `assembly`, `least`, `most`, °C, `least` not over `most` |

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

**1.5 Expressions.** `least_engagement`, `least_protrusion`, `torque` or `force`, and a load's `axial` and `shear` take one. Everything else is a number: a row's facts, the frictions, `scatter`, `entry`, the temperatures, and `thread` and `length`, which name a row. An expression in one of those would move the size and leave the head and the strengths of the old one.

**1.6 What the gate checks** is the text, and what kind of thing each ID names: types and ranges, each object's own rules (`thread_length` not over `length`, a `preload`'s keys for its `type`), each entry's feature there and a `hole`, `linear_pattern`, `polar_pattern`, or `mirror`, the caps. **It has no rule between two of a joint's own keys, nor between a joint and anything else.** An edit sets one field, so such a rule would lock both. What doesn't fit is the joint's error at the rebuild, and a change of size is a run of edits, each taken.

Ranges: lengths and diameters above 0 and at most a kilometre, `pitch` under `diameter` ÷ 1.226869 so a root is left, frictions above 0 and at most 1, `scatter` 0 up to but not 1, `torque` and `force` above 0, strengths and moduli as a material's, a load at most 10⁹ N. At most 1,000 joints.

## 2. Reading the holes

**2.1 An entry** has one kind in it:

- `{"feature": "<id>"}`: every hole of a `hole`; or of a pattern or mirror whose `copies` has holes, the originals and every copy.
- `{"walls": ["<name>", …]}`: exactly these cylindrical walls, by stable name, at least one. For an import's hole or a pocket's, for a whole-solid mirror's, and for leaving some holes out: a joint that means four of eight lists four.

**2.2 Screws.** Each wall is a face of a finished body with an axis and two ends. The walls of the first entry are the screws, one each, and every other entry must have one wall for each:

- **Parallel** when `angle` reads 0 between the two axes, at its nanodegree, and apart by `center_distance`: the reads an agent has, so it can measure what the joint judges.
- **A straight screw must pass.** Two clearance holes H₁ and H₂ across let a screw d through while their axes are within (H₁ − d)/2 + (H₂ − d)/2; more than two, while one place is inside them all. A tapped hole holds the screw on its own axis, so its term is 0. In the example that's 0.5 mm.
- **A hole with no partner is refused,** naming it, how far the nearest is, and what the clearances allow; its `candidates` are the walls that did pair, which are the names to write. So are two holes of one plate that take one screw, and a hole already in another joint.
- At most 1,000 screws.

**2.3 Plates.** Along each screw, from the head:

- **A plate's start and end are its body's faces there, not its wall's ends.** From each end of the wall, the hole's own faces about the axis (a chamfer's cone, a counterbore's floor and wall) are followed outward, while each goes on along the axis, to the face they open in. Else a deburring chamfer where two plates meet reads as a gap.
- **Positions are rounded once,** to the nanometre, from the head's seat; every length after that is a sum of integers. So the thicknesses add up to the grip, and "exactly enough thread" passes: in floats, 50 − (1.6 + 21.3) falls short of 27.1.
- **Plates 0 or 1 nm apart meet;** 2 nm or more, a gap or an overlap, is refused with its size.
- **A wall belongs to the finished body it's a face of.** Two neighbouring entries on one body are refused, since nothing is clamped between them; so is a wall in two faces, since a plate is one layer.
- The walls must come in `holes`' order. Which way a hole was drilled says nothing of where the head is.

**2.4 Seats.** The head sits on the first flat face square to the axis going out from its wall: a counterbore's floor, or the plate's face. The nut the same, at the other end. The grip runs from seat to seat, or to the tapped plate, washers included.

- The seat's inner edge is one whole circle about the axis, and what bears (the washer's `outer_diameter`, else the head's or nut's `bearing_diameter`) lies inside the seat's every other edge.
- In a counterbore, the washer or the head is no wider than the counterbore.
- A washer's hole passes the screw. A bearing diameter is more than the seat's inner edge, and than its washer's hole.

## 3. Fit, and what's said when it fails

Every row is an error of the joint: `feature` is its ID, `elements` the walls or faces, and the code `invalid_input` but where it says otherwise. **No error code is added.** Only a suggestion reads the tables.

| Fault | Parameter | Message, and suggestion |
|---|---|---|
| A wall that's gone | `holes.1.walls.0` | `reference_broken`, worded as a fillet's edge, with candidates |
| A hole that didn't build | | blocked on that hole, as M2.4 blocks |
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
| Too short | `screw.length` | `an M8 × 25 has 8.4 mm of thread in h0000002, and the joint asks for 12`; `an M8 × 30 has 13.4` |
| Too short for a nut | `screw.length` | `an M10 × 40 ends 2.4 mm short of the nut's far face`; `an M10 × 50 ends 7.6 past it` |
| Too long for a blind hole | `screw.length` | `an M8 × 30 goes 18.4 mm into h0000002, whose wall ends at 16`; `an M8 × 25 goes 13.4` |
| The shank meets the thread | `screw.thread_length` | `14 mm of the screw has no thread, and the plates are 11.6 thick, so it can't tighten` |
| No one length for every screw | `screw.length` | `the screws need from 23.6 to 43.6 mm`; `make a joint for each length` |
| `turned` the nut, with no nut | `preload.turned` | `the joint ends in a tapped hole, so there is no nut to turn` |
| The fingerprint isn't what's built | | `drift`, as a feature's |

The thread that counts is what lies in both the screw's threaded length and the hole's wall.

**A change of size is told, not done.** Setting `screw` to an M10 on the example leaves the joint failing three times: `holes.0`, `holes.1`, and `head_washer.inner_diameter`, each naming the size that fits. **This is for the maintainer to see:** question 1 above was put to him with "a change of size that carries to the holes", and this carries it as words, not as a rewrite. One edit can't be right for more than the holes: the washer, the engagement, and above all the torque change too, and 21 N·m left on an M10 gives it 0.38 of its proof load without a word. A rewrite can be added without touching a file.

**The joint alone fails.** Nothing reads a joint, so nothing is blocked by its error: bodies rebuild, export, and measure, and an edit or a commit that leaves it failing is taken. `check` reports it and exits as for any error.

**A warning,** `joint_past_limit`, one a joint, where a check's ratio is under 1 (section 4). It never fails anything. `parameter` is `loads.0`, or `preload` for a check with no load; `elements` are the walls of the screws concerned:

```json
{"code": "joint_past_limit", "message": "k0000001 \"Cover screws\": tightening is past its limit, 665.928 MPa against 640, a ratio of 0.961065, at 2 of 2 screws", "feature": "k0000001", "elements": ["h0000001.hole.Face(G wall s0000001.sketch.Vertex.e0000001)", "h0000001.hole.Face(G wall s0000001.sketch.Vertex.e0000002)"], "elements_total": 2, "parameter": "preload", "cause": "screw_proof is past its limit too, 0.972798 under \"lifting\"", "suggestion": "lower the torque, narrow its scatter, or take a stronger class or a larger screw", "candidates": [], "ranking": [], "advice": null}
```

`library_differs`, the materials design's, covers hardware by the same rule: its size's row by `standard`, `thread`, and `length`, its strengths' by `class` and `thread`. A screw longer than it need be is no warning; the read gives `shortest_standard_length`.

## 4. Strength

Arithmetic in the core, on the study's section 2, whose row numbers these are. It needs no worker but for the width.

**4.1 `preload`** is a torque or a force:

| `type` | Keys |
|---|---|
| `torque` | `torque` (N·m, the nominal the scatter is about, not the most), `turned` (`head` or `nut`), `thread_friction`, `head_friction` (under what's turned), `scatter`, `face_friction`, `roughness_rz` |
| `force` | `force` (N), `scatter`, `face_friction`, `roughness_rz`; `thread_friction` optional: left out, the screw is pulled and not turned, so tightening has no shear, and the read says so |

- **Every one is given; nothing is assumed.** A missing friction or scatter is refused, and the suggestion gives the usual values: 0.12, the middle of [ecss]'s class B, and a scatter of 0.25 lubricated or 0.35 as received.
- **`scatter`** is a proportion each way. Of [5020b]'s 30 measured preloads, 8 are outside ±25% and 3 outside ±35%. So the read gives a range, never one force.
- **`roughness_rz`** is `under_10`, `10_to_40`, or `40_to_160`, µm: the bands of [ecss]'s Table 6-3, for settling. Rz, not Ra.
- **The mean friction diameter** is halfway from what's turned's `bearing_diameter` to its seat's inner edge.

**4.2 From it, in order:**

1. **The nominal** (row 9), and the least and most, each by `scatter` (row 10; the wrench's own tolerance is left out, and said).
2. **The screw's give** δb and **the plates'** δc (rows 2 and 3: VDI's cone as [ecss] has it, layer by layer), and the share φ (row 6).
3. **Settling,** counted (row 11): 3 µm in the thread, and the table's for each face under a head or nut and each joint of plates and washers, by the shear column for a load with `shear`, and with no loads. Off the least only.
4. **Heat** (row 12): from `assembly` to `least` and to `most`, or none, whichever is worse for each check.
5. **What's left** in the plates: least, less settling, less cooling. **The screw's most:** the larger of most + heat + n·φ·`axial`, and `axial` alone.

**4.3 The width** the cone may reach is the model's, never typed: twice the lesser of

- the way to the plate's edge: from each of the hole's own faces between the plate's two ends, its least radius plus its least `distance` to any face not the hole's nor one it opens in, the least over the clamped plates;
- half the way to the nearest other screw's axis, of this joint or another.

Too narrow a width isn't safe everywhere: it raises the screw's share, which is safe, and lowers what settling and cooling take, which isn't for separation and slip ([ecss] 7.6.2.8 says as much of neighbours). **Past 8/3 of the bearing diameter** the read says `width_past_checked`: that's the one measured joint we have ([wileman], 100 mm on 37.5, its bearing assumed), where the cone gives 5.32 × 10⁶ N/mm and the tests 5.11 and 5.54. The solver study's meshed joint, at 3.53, may raise it.

**4.4 The checks.** Each gives `check`, `load`, `value`, `limit`, `ratio`, and `from`:

| Check | Value | Limit | |
|---|---|---|---|
| `tightening` | √(σ² + 3τ²) at the most preload, both stresses grown with it, τ on π·ds³/16 (row 14) | the screw's `yield_strength` | MPa |
| `screw_proof` | the screw's most | `proof_strength` × As | N |
| `nut_proof` | the screw's most | the nut's `proof_load` | N |
| `separation` | `axial` | what's left | N |
| `slip` | `shear` | `face_friction` × (what's left − `axial`), never under 0 | N |
| `head_pressure`, `nut_pressure` | the screw's most over the bearing ring | the plate's `yield_strength` | MPa |
| `stripping` | the screw's breaking load, `tensile_strength` × As | the thread's stripping load (row 16) | N |

- **`ratio` is limit over value,** least first; under 1 is past the limit. There's no factor, and no word like *safe*: a factor belongs on the load, and standards use a different one for each failure. A capacity of nothing gives 0. A value of nothing gives null, listed last.
- **Separation and slip** take all of the load off the plates (rows 8 and 13), since a stiffness chosen to be safe for the screw isn't for the plates.
- **`stripping`** says whether the screw breaks before its thread, so it needs no load and no `preload`. It's worked only from both shear strengths; a ratio of 0.7 to the tensile overstates 6061 and 7075 by 9 and 16%.
- **`not_judged`** is in every answer: `prying`, `bending`, `shear_past_slip`, and `fatigue` always; `temperature` when none is given; `washer_pressure` where there's a washer (no standard we found guarantees one a yield strength, and a hardness isn't one); `nut_corners` in a counterbore; `washers_overlap` where two do.
- **What a missing number costs.** The fit, the preload, and tightening need no material. With a modulus missing, settling is 5% of the nominal, and says so: too little on every joint we worked. Then `screw_proof`, `nut_proof`, and the pressures, which need the share, are null, naming the body and the key.

**4.5 Numbers.** On `libm` 0.2.16, as M7's expressions; no `powi`, no `mul_add`; sums from head to nut; each input one division from its integer. Results have 6 significant digits, and every comparison is made on the number as shown, so a ratio never reads 1 beside a warning. No strength number is ever stored.

**4.6 Expected values,** worked by hand in the study's section 3 and again by a script of ours; joints A and D there are published and are tests of the arithmetic too.

| | C: the example, M8 tapped | B: M10 × 40, 10.9, nut, two 12 mm steel plates 40 wide, 55 N·m |
|---|---|---|
| δb, δc, mm/N | 3.31543 × 10⁻⁶, 8.28330 × 10⁻⁷ | 3.49013 × 10⁻⁶, 6.06145 × 10⁻⁷ |
| φ | 0.199898 | 0.147975 |
| Nominal; least; most, N | 15,923; 11,942.2; 19,903.7 | 33,558; 25,168.5; 41,947.5 |
| Settling; warming; cooling, N | 2,413.27; 1,723.07; 1,148.71 | 3,661.86; none |
| What's left; the screw's most, N | 8,380.24; 21,826.7 | 21,506.6; 42,539.4 |
| `tightening` | 640 / 665.928 = **0.961065** | 940 / 881.6 = 1.06624 |
| `screw_proof` | 21,233 / 21,826.7 = **0.972798** | 48,131.4 / 42,539.4 = 1.13145 |
| `nut_proof` | | 60,300 / 42,539.4 = 1.41751 |
| `stripping` | 45,120 / 29,286.8 = 1.54062 | |
| `head_pressure` | 250 / 158.803 = 1.57427 | 355 / 194.132 = 1.82865, and `nut_pressure` the same |
| `slip` | 957.036 / 300 = 3.19012 | 2,701.33 / 2,000 = 1.35066 |
| `separation` | 8,380.24 / 2,000 = 4.19012 | 21,506.6 / 8,000 = 2.68833 |

- C with no `temperatures`: 9,528.96 left, 20,103.6 at most, `screw_proof` 1.05618, `separation` 4.76448, `slip` 3.76448. The usual torque and a warm day are together too much for this screw, and no single number says so.
- C by `force` 15,923 and no `thread_friction`: `tightening` 640 / 543.691 = 1.17714.
- C with no `temperatures` and the plates' modulus gone: 11,146.1 left. With `temperatures` given, nothing can be said of what's left, so separation and slip are null.
- B turned at the nut: a nominal of 34,012.5.

## 5. Rebuild, fingerprint, and names

- **When.** After the timeline is built and before the model is published, each unsuppressed joint in ID order, from the finished bodies' element maps and `describe`. A joint is never a step, never in a step's key, and never asks for a rebuild. `timeline` doesn't list it.
- **The width** is measured only for a joint with a `preload`, keyed by its bodies' keys and every unsuppressed joint's `holes`, and kept in the model and the rebuild cache. Everything else is worked out again each time. So `check` and the read ask no worker.
- **The fingerprint** is `{"screws", "grip", "thread"}`, the last two each least and greatest over the screws; `thread` is what's engaged, or what's past the nut. It catches the quiet case: a plate grows, the screw still holds enough, and only the diff shows it holds less. No strength is in it, so a corrected formula drifts nothing.
- **Its reach** is every feature in the chains of the bodies its walls end in. An edit there rewrites it as it does a feature's, and a change it doesn't reach is `drift`. `fingerprint_missing` applies.
- **Merges.** One branch thickens the cover, another sets the torque: git merges them, and `check` fails on the joint, `drift` or too short. `fmt` writes the first; the second waits for a longer screw.
- **No naming scheme.** A joint stores walls by the names they have. A screw is named, in reads and errors, by data: `{"joint": "k0000001", "screw": "<its head-side wall's name>", "item": "screw"}`, `item` one of `screw`, `head_washer`, `nut_washer`, `nut`. Its faces have no names until a document stores one.

## 6. Commands and tools

**6.1 Edits are the ones there are.**

- **`set_field`** takes a joint's ID as its `feature`. Two things are widened for it, for every feature too: a member an object may leave out (`preload.thread_friction`, `end.washer`, `screw.standard`) is added by its path and removed by null, wherever it sits; and `preload.type` or `end.type` alone is refused as `extent.type` is.
- **A longer screw is one edit.** `set_field` on `screw`, `head_washer`, `end`, or `end.washer` reads hardware as the adder does: by its row's keys alone it's filled whole, and `after` shows it. `{"standard": "ISO 4762", "class": "8.8", "thread": {"diameter": 8, "pitch": 1.25}, "length": 30}` is all it takes. It fills rows only, so an `end` given whole gives its least length. `screw.length` alone, refused under its `thread_length`, suggests this.
- **`remove_feature`** takes a joint out and answers with it, as `add_bolted_joint` takes it back. A joint is a child of every feature its `holes` names and of each wall's maker, so removing one of those is refused, naming the joint.
- **`suppress_feature`** on a hole takes its joints with it. `move_feature` refuses a joint.
- **Undo** steps: *Add joint Cover screws*, *Set Cover screws' screw*. `outline`, `text`, and `diff` have joints after the features:

  ```
  joints
    k0000001 "Cover screws" bolted holes h0000001, h0000002, screw ISO 4762 M8 × 25 8.8, … | screws 2, grip 11.6, thread 13.4
  ```

**6.2 `add_bolted_joint`** takes `session`, `revision`, `joint`, and `drilling`.

- **`joint`** is as the document writes it, less its fingerprint, so what `remove_feature` gave goes straight back. A key left out or null is left out, but for `id`, `end.least_engagement`, and `end.least_protrusion`, which are filled.
- **A row's keys fill the row.** A screw by `standard`, `class`, `thread`, and `length`; a nut by `standard` and `class`; a washer by `standard` and `class`; the nut's and washers' sizes by the screw's thread. A row is copied whole, never merged: any other key, and every key is wanted. No such row is refused, with the nearest as candidates.
- **The least lengths filled:** in a tapped hole, what makes the screw break before the thread, where both shear strengths are known (`screw_breaks_first`), else 1.5 diameters, said to be a rule of thumb (`one_and_a_half_diameters`); past a nut, two pitches (`two_pitches`), [5020b]'s for locking nuts. Rounded up to 0.1 mm, and given unrounded beside it. For the example's M8 that's 9.6 by the first rule (9.575) and 12 by the second.
- **It never refuses a joint for its fit:** once the gate takes it, it's added, failing if it fails.
- **M8's `add_joint` refuses `bolted`** and names this tool, so one tool adds the type in both documents.

**6.3 Drilling.** An entry may be `{"drill": "<a body's last feature>", "reversed": true}` instead, and then `drilling` is required: `sketch`, a sketch that's there, whose points are the holes; `fit`, `fine`, `medium`, or `coarse`; and `tapped_extent`, the tapped hole's `extent` less `reversed`, when the end is tapped and its plate drilled.

- It writes one `hole` a plate, ISO 273's size at that fit, and ISO 2306's drill with its `thread` in the last where it's tapped, then the joint: one edit, one undo step, refused whole.
- **`reversed` is a hole's own,** and required. The recipe is in the tool's description: sketch on the last plate's face the others sit on; `false` for that plate, `true` for each above. The command reads the text alone, and the model may be behind, so it doesn't guess. A wrong one is loud: a hole that changes nothing fails.
- The reply lists the holes, and each number filled with its row or its rule:

  ```json
  {"joint": "k0000001", "holes": ["h0000001", "h0000002"], "filled": [{"field": "end.least_engagement", "value": 12, "rule": "one_and_a_half_diameters", "unrounded": 12}, {"field": "screw", "row": "ISO 4762 M8 × 25, 8.8"}]}
  ```

**6.4 `bolted_joint`** reads it, from the current model or the published. Every screw is listed; one is given in full, the named one or the nearest a limit. For the example, with its second screw and its other checks cut short:

```json
{
  "joint": "k0000001", "name": "Cover screws",
  "screws": [
    {"name": "h0000001.hole.Face(G wall s0000001.sketch.Vertex.e0000001)", "seat": [15, 20, 30], "direction": [0, 0, -1], "grip": 11.6, "engagement": 13.4, "protrusion": null, "least": {"check": "tightening", "load": null, "ratio": 0.961065}}
  ],
  "shortest_standard_length": 25,
  "screw": {
    "name": "h0000001.hole.Face(G wall s0000001.sketch.Vertex.e0000001)",
    "plates": [
      {"entry": 0, "wall": "h0000001.hole.Face(G wall s0000001.sketch.Vertex.e0000001)", "body": "h0000001", "material": "a6082t05", "start": 1.6, "end": 11.6, "thickness": 10, "diameter": 9, "fit": "medium", "width": 30, "width_from": "b0000001.box.Face1"},
      {"entry": 1, "wall": "h0000002.hole.Face(G wall s0000001.sketch.Vertex.e0000001)", "body": "h0000002", "material": "a6082t05", "start": 11.6, "end": 27.6, "thickness": 16, "diameter": 6.8, "fit": "tap_drill", "width": null, "width_from": null}
    ],
    "width": 30, "width_past_checked": false,
    "screw_stiffness": 301620, "plates_stiffness": 1207250, "load_share": 0.199898,
    "preload": {"nominal": 15923, "least": 11942.2, "most": 19903.7, "settling": 2413.27, "warming": 1723.07, "cooling": 1148.71, "left": 8380.24},
    "loads": [{"name": "lifting", "axial": 2000, "shear": 300, "axial_in_all": 4000, "shear_in_all": 600, "screw_most": 21826.7}],
    "checks": [
      {"check": "tightening", "load": null, "value": 665.928, "limit": 640, "ratio": 0.961065, "from": "joint"},
      {"check": "screw_proof", "load": "lifting", "value": 21826.7, "limit": 21233, "ratio": 0.972798, "from": "joint"}
    ]
  },
  "not_judged": ["bending", "fatigue", "prying", "shear_past_slip", "washer_pressure"],
  "problems": []
}
```

- `fit` is which of the present thread's rows the hole's diameter is exactly, or null: a label for a reader, read by no check.
- `from` is `joint` for its own `loads`; a study's, later.
- **`joint: null`** gives every joint in brief, and `hardware`: each distinct item with its designation, count, and mass, two items under one designation with different numbers in two lines. So there's no `bill_of_materials`.
- A joint that doesn't fit is answered too, null where it has no number, its errors in `problems`.

**6.5 The tables** are the materials design's `library`: `screws`, `nuts`, `washers`, and `classes`, each row shaped as this document takes it. First, M5 to M12 coarse: ISO 4762, ISO 4032, ISO 7089, and ISO 898's classes 8.8, 10.9, and 12.9 with their nuts. **Every value has two public readings,** as a material's; a value two sources don't agree on is left out. Found so far: the washers, ISO 4762's heads, the three classes, and class 8 and 10 nuts' proof loads agree ([the toolbox](https://www.engineeringtoolbox.com/metric-nut-proof-load-d_2029.html), [Boltport](https://boltport.com/specifications/iso-898-2/)); hex nuts' bearing diameters mostly don't, and each length's `thread_length` is still to be found twice. A row without it is refused by name, asking for the number. No row has a shear strength, since no source guarantees one, so `stripping` waits for someone to type it.

**6.6 The tools' bytes,** name, description, and input schema, as the tool ruling counts them, from drafts:

| | Bytes | |
|---|---|---|
| `add_bolted_joint` | 4,049 | of 4,096; its description 906 characters of 1,024 |
| `bolted_joint` | 1,956 | its description 711 |
| `hardware` on `render`, `meshes`, `export` | 351 | 117 each |
| `thread` on `add_feature`'s hole | 443 | |
| **In all** | **6,799** | of 8,000 |

- **`add_bolted_joint` fits only because it's loose** where a first call can be: the hardware by its row's keys is in the schema's words, and the every-number forms, a load's keys, and the temperatures' are typed only in `schema`. The gate checks them all. That bends the tool ruling's "each input schema complete", for specials, so it's marked for veto.
- **If it grows,** cut in this order: `temperatures` and `note`, which `set_field` can set after; then `loads`; then the drilling, to a tool of its own, which would want more than the 1,201 bytes left. The entries, the row's keys, `end`, and `revision` stay. **It will grow once:** an assembly's `instance` and `locate` are some 330 bytes, so the first two cuts are made then, or the tool is named past 4,096.
- **`render`, `meshes`, and `add_feature`** are held at their own bytes by the ruling, so each asks for its by name.
- **In the server's `instructions`:** "Join plates with screws by add_bolted_joint, which can drill them; bolted_joint says whether the screws fit and what they hold. A thicker plate can leave a screw too short: read it again." (187 characters.)
- **Not before** M7.5's tools and the first trim have merged: today's list has 130 bytes left.

## 7. The two costs the study flagged

**7.1 A tapped hole that gets shallower as the plate above grows.** A hole's depth is measured from its sketch's plane, so one sketch on top of both plates gives the lower hole less thread for every millimetre the upper one grows.

- **Now: draw where the plates meet.** One sketch on the tapped plate's own face, the tapped hole down from it, and each plate above `through_all` with `reversed: true`. The upper plate can then grow and the lower hole doesn't move. That's what the command's recipe gives, and it needs nothing new. It hasn't been run yet; BJ.2 pins it on two documents: this one, the cover from 10 to 15, the base at 46,788.400338 mm³ before and after and the cover from 22,727.654975 to 34,091.482463; and docs/ports/bodies.md's plates (#788), 35,078.934827 below, and 27,273.185970 above at 12.
- **What that can't do** is a counterbore in the clamped plate over a tapped hole, since a head cut starts at the sketch's plane too. The command draws no head cut, and a head cut by hand in the upper plate wants its own sketch on top.
- **Later: `start` on a hole,** a step of its own with docs/ports/hole.md extended first. Optional, after `sketch`; left out, the sketch's plane, so no hole changes. Its value is a draft's `neutral`: a planar face by name, an origin plane, or a plane's ID, parallel to the sketch's plane. The depth, head, and drill point count from it. FreeCAD's main has the behaviour (`f394f1b669`, `StartType` *Reference*).
- **The command never writes `"=top_t + 12"`.** By hand it's allowed, and `least_engagement` says when it goes stale.

**7.2 Holes in two files.** An edit across two parts' files can't be saved as one: no file system writes two files at once, and a rollback of one would leave the other drilled.

- **Now: join only.** An assembly's joint names holes its parts already have. Each part's file holds its own holes, as it must to be printed or milled alone.
- **After M8, a command across open sessions,** its own design: every edit checked against its own document before any is applied; each session already in a transaction, and none committed by the command; the reply naming every feature written in every file. The unit that lands together is the git commit.
- **Never** an atomic save of several files, nor an assembly that cuts its parts.

## 8. The hardware shown

- **`render`, `meshes`, and `export` gain a required `hardware`,** true or false, and `meshes`, `mass_properties`, and `export` a `hardware` list beside the bodies, never among them, each item by section 5's data. A 3MF with `hardware: true` is refused in words. STEP gives each item as a product of its own where it stands, named by its designation.
- **The shapes** are built by the kernel from the file's numbers: a cylinder d across and a head, a ring, a hexagon with a hole. No thread, no socket.
- **The mass** is worked from the numbers, not the shape: shank at d, thread at its pitch diameter d2, head as drawn; a nut's hexagon less d2. The read says the socket and the thread's form aren't counted. By hand, at 7,850 kg/m³: the example's M8 × 25 is 16.2995 g and its washer 1.8293; B's M10 × 40 35.8735, its nut 10.4001, its washers 3.5728 each.
- **`interference`** (the read docs/ports/bodies.md plans, #788) lists a screw against its own tapped plate and marks it as thread. The M8 in the example shares π(4² − 3.4²)·13.4 = 186.912197 mm³ with the base.

## 9. In an assembly, and in a simulation

**In an assembly,** after M8, the same object:

- Each entry gains `instance`, the chain of IDs that finds the part. Entries all in one instance are refused, pointing to the part's own file. A part's own joints come with each of its instances.
- **It holds its parts as `fixed` does, and nothing more.** Which holes place the parts is stored, since position can't say it before they're placed: `locate`, required there and refused in a part: `{"screw": [<a wall a plate>], "turn": {"type": "screw", "walls": [<a wall a plate>]}}`, or `"turn": {"type": "axes", "axes": ["+x", "-y"]}` for a single screw. A frame's z is the screw's axis, its origin where that crosses the faces that meet, its x toward the turn.
- A joint that doesn't fit still holds. One whose `locate` is gone is left out of the solve, and says so.

**In a simulation,** the levels of the study's section 5, each shipped once it gives a known answer:

| Level | What | Ships when |
|---|---|---|
| 0 | Section 4, on typed loads | this design |
| 1 | One body held at its holes, each reaction read into section 4 | a hand-worked split |
| 2 | Bodies tied round each screw | the study's row 19: 2,573.9 N on a stiff plate |
| 4 | Solid screws, contact, preload | the study's appendix, 35,003.33 N; and B meshed, the screw taking 0.11 to 0.18 of the load |

Each gives the moment at a screw beside its forces, in `not_judged`. Level 3, screws of beams, is skipped. The plates touch and aren't glued, because the joint says so.

## 10. Tests

FreeCAD has no bolted joint, so there's no oracle but the published joints and hand work. Each expected value is from the source beside it, not from the code.

| What | Expected | From |
|---|---|---|
| Joints A and D | the study's section 3: δb 3.0689 × 10⁻⁶, φ 0.2689, preload 15,294 N, and the rest | [ecss] 7.14; Shigley's Example 8-5 |
| Joints B and C, each part | section 4.6 | by hand, twice |
| Shigley's and [wileman]'s stiffness beside VDI's, on A to D | within 10% where each applies | the study, 2 |
| The example built and read | 2 screws, grip 11.6, engaged 13.4, the volumes of 7.1, C's checks | by hand |
| The cover from 10 to 15 | too short, 8.4 of 12, an M8 × 30 named; that edit fits, 13.4 | by hand |
| B's plates from 12 to 15 | 2.4 short, a 50 named | by hand |
| Eight holes over four | refused, the four pairs its candidates; those four listed, 4 screws | section 2 |
| Axes 0.499999, 0.5, and 0.500001 mm off, ⌀9 over a tapped M8 | taken, taken, refused | section 2.2 |
| A deburred rim where plates meet; a counterbore facing one; a round plate on its hole's own axis; a slot | grip unchanged for two; the round plate's edge is not its hole's; the slot refused | section 2.3 |
| Plates 0, 1, and 2 nm apart | taken, taken, refused with 0.000002 mm | section 2.3 |
| `least_engagement` 27.1, grip 1.6 + 21.3, a 50 mm screw | fits | exactly 27.1, where floats give 27.099999999999998 |
| A pocket cut last, under a head | no seat, on the joint alone; every body still built | section 1.1 |
| Setting `screw` to an M10 | three errors, each suggestion applied in turn until it fits | section 3 |
| A torque changed, on a kernel that counts calls | no call | section 5 |
| A hole suppressed; removed; its sketch removed | the joint suppressed with it; refused, naming the joint; refused, naming the holes | section 6.1 |
| Every document in `tests/golden/`; `remove_feature`'s reply given back | byte for byte | sections 1, 6 |
| A hundred screws in a plate | the width's measure timed in its pull request; asked in one request if it takes longer than the rebuild | section 5 |
| Generated joints, each result's bits | the same on macOS ARM and Linux x86 | invariant 5 |
| Each refusal of sections 1.6 and 3 | its words and path | those sections |
| **Done:** an agent, given only `silico serve` | models two plates, drills and joins them, thickens the cover, reads which screw fits, sets it, and exports the plates | recorded, as the bracket is |

## 11. Protected changes

Listed, and **not made** here. Each lands with its step, approved there.

1. `document-schema.json`: `joints`, the bolted joint and its objects, a hole's `thread`; later a hole's `start`.
2. `warning-codes.txt`: `joint_past_limit`, appended (`library_differs` is the materials design's).
3. `commands/`: `add_bolted_joint` and `bolted_joint`, new; `add_feature` (`thread`); `render`, `meshes`, `export`, and `mass_properties` (`hardware`); `set_field`, `remove_feature`, `suppress_feature`, `move_feature`, `outline`, `diff`, `check`, and `version` (its limits: `joints` 1,000, a joint's screws 1,000).
4. `tools.json`: the two tools and the widened four.
5. `tests/golden/bolted-joint.silico`, new, section 1's document; and `tests/determinism/joint-reference.json`, new.
6. **ARCHITECTURE.md:** invariants 6 and 7's clauses, and a sentence in *Document model*.

## 12. Steps

Each is one pull request, on two bodies in one part.

| Step | What | Waits for | Done when |
|---|---|---|---|
| **BJ.1** The arithmetic | Section 4 as a module of the core with no document in it, and its reference | nothing | A to D |
| **BJ.2** The stack | From walls to screws, plates, seats, and widths, on the real kernel, with no format | nothing | Section 10's rows on holes; section 7.1's volumes |
| **BJ.3** A tapped hole | `thread` on `hole` | nothing | A golden hole; every other unchanged |
| **BJ.4** The tables | Screws, nuts, washers, and classes in `library` | QM.4 | Every value's two sources in its test |
| **BJ.5** The joint in the document | `joints`, fit only; `add_bolted_joint` joining holes that are there; the edits; the invariants' clauses agreed | BJ.3, BJ.4, QM.1 | The golden document; an edit of each kind; undo |
| **BJ.6** The joint rebuilt | Fit, its errors, the fingerprint, and `bolted_joint` without checks | BJ.2, BJ.5 | An agent joins two plates, thickens one, and is told the length that fits |
| **BJ.7** Strength | `preload`, `loads`, `temperatures`, the checks, `joint_past_limit` | BJ.1, BJ.6, QM.2, QM.5 | Section 4.6 through the command |
| **BJ.8** Drilling | `drilling`, and the done test | BJ.6 | Section 10's last row |
| **BJ.9** The hardware | Shapes, `hardware`, masses, STEP | BJ.6, QM.3 | Section 8's masses; the STEP read back by FreeCAD |

QM.1 to QM.5 are the materials design's. BJ.1 to BJ.3 may start now. After BJ.9, each its own: a hole's `start`; hex and countersunk screws, M3 to M24, inch; the app, once its prototype is approved; assemblies, after M8; the simulation's levels.

Between BJ.5 and BJ.6 a document could hold a joint that nothing judges, so BJ.5 merges only once BJ.6 is ready to follow.

## 13. Decided, and how to undo it

**Awaiting Trevin,** each recommended:

| | If he says otherwise |
|---|---|
| **1. A joint joins holes; one command drills and joins** | Owning them: the command already writes the holes, so they'd be marked as the joint's and edited through it. A joint and its holes convert one way or the other by `fmt` before the first release |
| **2. A screw never changes length by itself** | A `length` that may be `"shortest"` is an addition; no file changes |
| **3. Screws aren't bodies** | `hardware` could default to in, in the app, any day. As bodies they'd need names and a rule for what one feature makes (D2), a format change |

**By Fable on 2026-12-24,** in six sets on the study's options and this draft, the maintainer's veto open on each. The rulings are in the decisions log whole (sets C to H).

| Choice | Undone by |
|---|---|
| **1.1:** `joints` beside `features`; invariants 6 and 7 | before the first release, `fmt` puts each at the timeline's end; after it, a version |
| **1.2:** `end` and `preload` as objects with a `type`; loads on one screw | `fmt`; a load on the whole joint is an addition |
| **1.3:** the numbers stored beside the designation; the key names; a nut's `proof_load` | a designation-only form is an addition; names by `fmt` |
| **1.4:** `thread` on a hole | `fmt`, before release |
| **1.5:** no expression in `thread` or `length` | widened any day |
| **1.6:** no fit in the gate | a rule can leave the gate any day; one can't enter it without refusing files |
| **2:** entries; no unpaired hole; no skip list; 1 nm; the walk to the plate's face | loosened any day |
| **3:** a size told, not rewritten; no error code; one warning | a rewrite is an addition; a code can't be taken back |
| **4.1:** every number given; `turned`; the roughness words | optional later is free; `fmt` for the words |
| **4.2, 4.3:** VDI's cone; the count for settling; the width and its 8/3 | free: nothing is stored. After `joint-reference.json`, the maintainer approves |
| **4.4:** the checks' names; ratio as limit over value; no verdict | free until the read ships |
| **5:** the fingerprint; no naming scheme | `fmt` drops it; a scheme comes with the first stored name |
| **6:** two tools; rows filled by `set_field` too; loose hardware in the tool's schema | free before the first release |
| **7:** the sketch where plates meet; `start` later; no edit of two files | `start` before it ships |
| **9:** `locate`; the levels | before M8's joints ship |

**Two narrowings are this note's own:** a washer has no `yield_strength` (set F listed one), since nothing would read it and no source gives one; and `not_judged` has `washer_pressure` in its place. Either can be added without a version.

**Hardest to undo:** `joints` in a part, `end` and `preload`, the hardware's key names, a hole's `thread`, the entries, and `turned`. **Fable is least sure of** a size told and not rewritten; the walk to a plate's face, not yet tried on the kernel; the nanodegree test once an assembly's poses are solved; `width_past_checked`, true of most lone screws in wide plates; and `stripping` as the screw's breaking load against the thread's.

**Left open:** a group's load split by statics; prying; a thread shorter than its hole; a dowel or a shoulder screw; bolts to ground; the 1,000 in both caps, taken from patterns; and what `interference` marks beyond a thread.
