# Design: forces, stresses, and materials

**Status: a design, for review. It changes the document's format, so every choice marked FORMAT is for the maintainer's veto;** Fable decided them on 2026-12-24 (section 12). QM.1, the block, QM.2, a body's material, and QM.3, its mass, are built; the rest isn't (section 11). It gives what a bolted joint (docs/study/bolted-joints.md, #786) and a simulation (docs/ports/fem.md, #777; docs/study/simulation-ux.md, #772) both need from a document, designed once:

- the numbers a document holds today are lengths, angles, proportions, and counts; this adds forces, torques, stresses, densities, and the rest, and says how expressions and parameters read them (sections 1 and 2);
- a material on each body: where it's kept, what it holds, which body has which, and the library it's copied from (sections 3 and 4);
- the refusals, the commands, what a body with no material may still do, the tests, the protected changes, and the steps (sections 5 to 11).

`"silico"` stays 1 (D5) and no feature's `v` changes; a Silico without this refuses a file that holds a material, naming the key it doesn't know. *M7.0* is docs/design/m7.0-parameters.md, *D4* and *D6* are docs/design/m2.1-document-format.md's, and *the tool ruling* is Fable's of 2026-12-24 on the MCP tool list's size.

What the two readers need, and when each is asked for:

| | A bolted joint | A simulation |
|---|---|---|
| Force, N | its loads, its preload | loads |
| Torque, N·m | tightening | a moment, later |
| Stress, MPa | the screw's proof, yield, and tensile stress | a pressure |
| Density | the hardware's mass | gravity, frequency |
| Modulus, Poisson's ratio | the plates' stiffness | always |
| Expansion | a joint warmed or cooled | thermal stress, later |
| Yield | pressure under a head | the safety factor |
| Shear strength | a thread stripping | |

## 1. Numbers with these units (FORMAT)

Each is held as a length is (D4): a plain JSON number in one fixed unit, read from its digits into an `i64`, never through a float, and written back as the shortest plain decimal. A value more precise than its decimals is refused, never rounded.

| Quantity | Type | Unit | Decimals | Largest |
|---|---|---|---|---|
| Force | `Force` | N | 6 | 9.2 × 10¹² |
| Torque | `Torque` | N·m | 6 | the same |
| Stress: a pressure, a strength, a modulus | `Stress` | MPa | 6 | the same |
| Density | `Density` | kg/m³ | 6 | the same |
| Temperature | `Temperature` | °C | 6 | the same |
| Thermal expansion | `Expansion` | millionths per kelvin | 6 | the same |
| Acceleration | `Acceleration` | m/s² | 6 | the same |
| Friction, Poisson's ratio | `Proportion`, as today | none | 9 | |

- **The units are the ones people write.** A wrench and every tightening table say N·m, a drawing says MPa, a data sheet kg/m³. They're fixed by the format, as an angle's degree is, so the `units` header doesn't change and no document written today changes a byte.
- **One stress type.** A pressure, a strength, and a modulus are one unit, as a radius and a depth are both lengths; the field says which. A modulus is 210000, not 210 in another unit.
- **A temperature is a point on the scale, never a difference.** A field that wants a difference takes two temperatures.
- **The held unit is a power of ten from the written one**, so nothing is converted by a rounded factor. A torque of 21 N·m is 21,000,000 millionths, and 21,000 N·mm to the arithmetic: `millionths as f64 / 1e3`. A result in N·mm goes back by `round_to(held, 3)`, once.
- **Each type arrives with its first field.** None is added before something reads it.

**Not taken:** a string with its unit (`"21 Nm"`), since strings in a number's place are expressions (D4); units in the header, which every reader would then have to branch on; floats; and torque in N·mm, coherent with the rest but written by nobody (an M10 would be `49000`).

## 2. Expressions and parameters (FORMAT)

The expression people will want first is a cover's pressure shared among its screws:

```json
{"name": "lift", "kind": "force", "value": "=p * pi * (bore / 2) ^ 2 / bolts"}
```

with `p` 0.6 MPa, `bore` 80 mm, and `bolts` 4: 0.6 · π · 1,600 / 4 = 753.982237 N. The language has to know that MPa times mm² is newtons.

**2.1 One more exponent.** M7.0's unit is an exponent of length and one of angle, held in mm and degrees. It gains one of **force**, held in newtons.

| | force | length | held |
|---|---|---|---|
| Force | 1 | 0 | N |
| Stress | 1 | −2 | N/mm², which is MPa |
| Torque | 1 | 1 | N·mm |

Mass, time, and temperature stay out: no expression makes a density, an acceleration, or a temperature. A full system of mass, length, and time, held in tonnes, millimetres, and seconds, can replace this one later and change no value: N and MPa come out coherent there too, and (force F, length L) goes to (mass F, length F + L, time −2F) one to one, so two units agree in one exactly when they agree in the other.

**2.2 Unit words.** Nine more, each read only after a number or a `)`, as M7.0's seven are:

| Word | Is | Factor to the held unit |
|---|---|---|
| `N`, `kN`, `lbf` | force | × 1, × 1000, × 4.4482216152605 |
| `Nm` | torque | × 1000 |
| `Pa`, `kPa`, `MPa`, `GPa`, `psi` | stress | ÷ 1000000, ÷ 1000, × 1, × 1000, × 0.006894757293168362 |

- **Matched exactly, and never reserved.** M7.0 reserves its seven words in any case, so no parameter is named `m`. Reserving `N` so would take `n`, which M7.0's own examples use for a count, and `psi`, a natural name for an angle. So `Reserved::of`, which lower-cases a word and asks for a unit word, goes on asking for M7.0's seven alone. Reserving isn't needed: a word after a number is refused today, whatever it is (`2 n`: "n where an operator should be"), so reading a unit there changes no document that reads today. A parameter may be named `N`; `N * 2` reads it, and `2 N` is two newtons. A word in that place is never a parameter, so `readers` doesn't list one there and `rename_parameter` doesn't touch it.
- **The one trap** is a parameter named as a unit of its own kind, a `force` named `N` or a `stress` named `Pa`, with `2 N` typed for `2 * N`. Anything else is caught by the field's kind. The language has never multiplied without a `*`, so it's accepted.
- **`Nm`** is there because a unit can't follow a unit (`21 N m` is refused), and without it a torque is `21 N * 1 m`. A torque in other units is written that way: `18 lbf * 1 ft`.
- **The factors** are exact but for `psi`: `lbf` is 0.45359237 × 9.80665, and `psi` is the f64 nearest that over 645.16, written as a literal, since dividing the two as f64s gives its neighbour. `Pa` and `kPa` divide, since multiplying by 0.001 isn't the same as dividing by 1,000 (47674.04 × 0.001 is 47.674040000000005).
- **Left out:** `bar`, `kgf`, `K`, `degC`, `degF`, `lbf_in`. Each can be added when a field wants it. A temperature's words wait because `degC` would have to mean both a point and a difference.
- **No later unit word** may match a reserved word, or another unit word, ignoring case.

**2.3 A bare number takes no force.** `width - 8` is a length because M7.0 lends a plain length's or angle's unit to a bare number beside it. **It doesn't lend these:** `load - 200` is refused, asking for `200 N`. SolidWorks' help doesn't say what it does with a bare number (docs/ux/solidworks.md, §8). Refusing can be relaxed any day and lending can't be taken back, and a torque's bare number would have two readings, N·m as written and N·mm as held.

**2.4 `round`, `floor`, and `ceil` refuse a torque.** They round the held number, so `round(21.4 Nm)` would round 21,400 N·mm and change nothing. `round(T / 1 Nm) * 1 Nm` says what's meant, and is what the refusal suggests, with the function typed and its argument in parentheses where it has an operator. On a stress or a force the held unit is the written one, so they work as on a length.

**2.5 Parameters' kinds.** `force`, `torque`, and `stress` join `length`, `angle`, and `number`, each with the first field of its kind. Their literals are spelled as the field's: `{"name": "load", "kind": "force", "value": 2000}`.

**2.6 Fields.** A force's, a torque's, and a stress's field takes an expression, as M7.0's section 3.2 has a length's. A density's, an expansion's, an acceleration's, and a temperature's take a number alone, and so does everything a material holds (section 3): those are copied facts, not design intent.

**2.7 The Modify box** reads units by the same code (`sketch_tools::read_typed`). No box holds one of these fields yet, but the words are read as soon as they land: `6 N` typed for a length goes from a word that can't be read to `a force, and … is a length`.

## 3. Materials in the document (FORMAT)

```json
{
  "silico": 1,
  "units": {"length": "mm", "resolution": "1nm"},
  "naming": 11,
  "materials": [
    {"id": "a6082t05", "name": "EN AW-6082-T6", "density": 2700, "elastic_modulus": 70000, "poisson_ratio": 0.3, "thermal_expansion": 23, "yield_strength": 260, "tensile_strength": 310, "source": "EN 755-2; EN 1999-1-1", "library": "EN AW-6082-T6, extrusion, over 5 to 15 mm"},
    {"id": "s355j216", "name": "S355J2", "density": 7850, "elastic_modulus": 210000, "poisson_ratio": 0.3, "thermal_expansion": 12, "yield_strength": 355, "tensile_strength": 470, "note": "Certificate asked for"}
  ],
  "material": "a6082t05",
  "features": [
    {"id": "b0000001", "type": "box", "v": 1, "name": "Cover", "position": [0, 0, 15], "length": 60, "width": 40, "height": 10},
    {"id": "b0000002", "type": "box", "v": 1, "name": "Base", "position": [0, 0, 0], "length": 60, "width": 40, "height": 15, "material": "s355j216"}
  ]
}
```

The cover has the part's material, EN AW-6082-T6, and weighs 24,000 mm³ × 2,700 kg/m³ = 64.8 g. The base has its own, S355J2: 36,000 × 7,850 = 282.6 g.

**3.1 The values are in the document.** `materials` comes after `parameters`, one material to a line, sorted by ID as a sketch's lists are, so fewer merges conflict: two branches that each add a material to a file with one or none always do, and with ten about one in five do. Keeping both lines settles it. A branch that changes the part's `material` and one that adds a body merge cleanly, and the new body takes the new material. The block is left out when empty, so every document written today keeps its bytes. A library's correction can then never move an old result, which is what a file that says everything it means has to promise. A library name alone was the other way: shorter, and wrong the day a table changes.

**3.2 A material:**

| Key | | |
|---|---|---|
| `id` | required | 8 characters, as a feature's, and unlike every feature's and other material's |
| `name` | required | what people call it: 1 to 64 bytes; two may share one |
| `density` | kg/m³ | above 0, at most 100,000 |
| `elastic_modulus` | MPa | Young's: above 0, at most 10,000,000 |
| `poisson_ratio` | | above −1, below 0.5 |
| `thermal_expansion` | millionths per kelvin | −1,000 to 1,000 |
| `yield_strength` | MPa | the yield strength, or the 0.2% proof strength where there's no yield point: above 0, at most 1,000,000 |
| `tensile_strength` | MPa | ultimate: the same range |
| `shear_strength` | MPa | ultimate: the same range |
| `source` | text | where the numbers are from: 1 to 1,000 bytes |
| `library` | text | the built-in row they were copied from (section 4): 1 to 1,000 bytes |
| `note` | text | 1 to 1,000 bytes |

- **Every key but `id` and `name` may be left out,** which says it isn't known. A missing value is never filled in, assumed, or worked out from another: a joint or a study that needs it says so (section 8). So none is written empty either: `"source": ""` is refused, and a `library` naming nothing has no reading.
- **At 20 °C, isotropic, linear.** Wood, fibre laminates, plastics that creep, and curves by temperature are later additions; each would be a new key.
- **No shear modulus:** it follows from the other two, and a third number can only repeat them or contradict them, as it does by more than 3% on 11 of FreeCAD's 125 cards.
- **No check between keys.** A tensile strength under the yield is for the reader to see; the ranges only keep a number in the wrong unit out.
- **A screw's proof strength isn't here.** It belongs to the screw and its class (docs/design/bolted-joints.md, next).
- **The words are whole** (`shear_strength`, not `shear`), because a file has no schema beside it, and `"shear": 180` next to a modulus reads as a shear modulus.
- **An ID, not the name, says which.** A parameter's name is its identity because expressions are written with it. A material's isn't written in anything, so it follows ARCHITECTURE.md's rule for IDs, a rename touches one line, and the edits that take an ID (`set_field`, `remove_feature`) take a material's with no tool of its own. A raw diff then shows `"material": "s355j216"`; `outline` and every read print the name beside it.

**3.3 Which body has which.** SolidWorks' rule: "you can apply a material to the entire part, which affects all bodies in the part, or to one or more individual bodies", "Bodies without an assigned material inherit the part material", and "The body material overrides the part material" ([Materials in multibody parts](https://help.solidworks.com/2027/english/SolidWorks/sldworks/c_multibody_materials.htm)).

- **The part's** is the document's `material`, a material's ID, after `materials`; left out when there's none.
- **A body's own** is `material` on the feature the body starts at, one with no `base` that makes a solid (a primitive, or a pad, revolve, loft, sweep, or helix without a `base`; an import, when there is one). It's written before `note`.
- **A body's material** is worked out from the text alone: follow `base` from its last feature to the one with none, take its `material`, else the part's, else none. Suppressing a feature never changes it.
- **On a feature with a `base`** it's refused, naming the feature its body starts at and what that one holds. Allowed there, a body could change material half way up, and two features could disagree.
- **It follows the body when its holder goes.** Where `remove_feature` takes out the feature that holds a `material`, or `move_feature` gives that feature a `base`, the `material` goes to the feature the body then starts at. The result says so in `material_moved`: the material, the feature that held it (`from`), and the feature that holds it now (`to`); null where none moved. It isn't an entry of `rewired`, which says which feature a `base` or a `tool` names, each entry reaching what uses it: a `material` reaches nothing.
- **Nothing else moves one.** A boolean that `add_feature` puts into a chain (`before`) makes that chain's body start at the boolean's `base`, whose material it then is, by 3.4: a steel pad taken as the `tool` of a `cut` from an aluminium block leaves an aluminium body. `set_field` sets its one field: a pad whose `base` is taken away starts a body of the part's material.
- **An edit that changes a body's material without naming one says so.** `add_feature` and `set_field` answer with `materials`, one entry a body, by its last feature, with `from` and `to`; empty unless the edit changed which feature a body starts at. The bodies are those `outline`'s `bodies` line lists, less one whose last feature is new. An edit that names a material (`set_field` of a `material`, or of a material's key) lists none: its `before` and `after` say it.
- **Putting a removed start back** takes one step more than docs/design/m5.0-app.md's A9 has: add the feature again, take the `material` it had passed on off its consumer (`set_field`, null), then set the consumer's `base`. In that order each passes the gate, and the document comes back byte for byte.
- **So no typed edit takes a `material` away, or writes over one, without its own answer holding it:** in `before`, in `material_moved`, or in the feature or the material removed.

A `bodies` list keyed by feature was the other way. It's a second list to keep in step with the first, and it leaves entries for bodies that are gone.

**3.4 Two materials joined.** A `fuse` or `common` gives a body with its `base`'s material. Where the tool's body has one and it isn't the base's, `check` warns `tool_material_dropped`, naming both. It isn't refused, since the shape is right and only what it weighs is in doubt. A `cut` never warns: nothing of its tool is left. The warning is of a boolean that built, its `feature` the boolean and its `parameter` `tool`. The edit that makes the boolean doesn't say it, on purpose: no body that was there has changed material, the tool keeps its line in the text, and a warning that stays until it's mended says more than an answer read once. So `check` before a commit, as docs/mcp.md's workflow has it.

**3.5 What a material changes.** Nothing that's built. A feature's `material` is to its step's key as its `name` and `note` are; no fingerprint holds it, an edit to one rebuilds nothing, and, reaching no feature, it can't hide drift. A study's key and a joint's numbers read a material's *values*, so a rename leaves a result current. Each edit is an undo step: *Add material S355J2*, *Set S355J2's density*, *Set the part's material*, *Set Base's material*, *Remove material S355J2*.

**3.6 In an assembly** (docs/roadmap/m8-assembly.md, #787) `materials` and `material` are refused: a part's bodies bring their own. An override per instance is a later question.

## 4. The library

A table in the core, as `hole_sizes` is: data that a command copies from. **No rebuild and no result ever reads it;** only the warning of 4.4 compares a document with it.

**4.1 A row** has its `name`, which is unique and never changed or used again (`EN AW-6082-T6, extrusion, over 5 to 15 mm`); the `standard`, `form`, and thickness it holds for (`over` and `to`, mm); and a `material`, as `add_material` takes one, with a short name (`EN AW-6082-T6`), its values, and a `source` naming both readings. A row found wrong is retired and another added, since files hold its name.

**4.2 Where the numbers come from:**

- **Two public readings of every value, made independently,** of a standard or a handbook: what the second guards against is a slip in the first. They agree when the finer, rounded to the coarser's digits, is the coarser's (0.101 lb/in³ is 2,796 kg/m³, and NASA's 2.80 g/cm³ agrees). The one stored is the standard's or the handbook's own. A value they don't agree on is left out of the row, never averaged.
- **Strengths are the least guaranteed,** in the weakest direction, for the form and thickness the row names, and rounded down to 0.1 MPa where the source is in ksi. A typical value is never put in a strength's place.
- **Nothing is worked out:** a steel's standard gives no shear strength, so its row has none.
- **Not FreeCAD's cards.** Its 125 are 95 LGPL-2.0-or-later, 18 CC-BY-3.0, 4 CC-BY-SA-4.0, 2 CC-BY-4.0, 1 GPL-2.0-or-later, and 5 with no licence, and enough are wrong that each would need checking against a standard anyway: 1.4301 stainless with an expansion of 11 (16) and a density of 7,800 (7,900), a card named S335JR for S355JR, PET with a shear modulus of 0.0385 GPa where its own E and ν give 1.16.

**4.3 The first rows.** Each value below was read in the sources beside it on 2026-12-24; the step that builds the table finds what's missing or leaves it out.

| Row | ρ | E | ν | α | Yield | Tensile | Shear | Read in |
|---|---|---|---|---|---|---|---|---|
| S235, 3 to 16 mm | 7850 | 210000 | 0.3 | 12 | 235 | 360 | | [eca], [spaw], [vol] |
| S355, 3 to 16 mm | 7850 | 210000 | 0.3 | 12 | 355 | 470 | | [eca], [spaw], [vol] |
| S355, over 16 to 40 mm | 7850 | 210000 | 0.3 | 12 | 345 | 470 | | [eca], [spaw], [vol] |
| 1.4301, hot-rolled plate, to 75 mm | 7900 | 200000 | 0.3 | 16 | 210 | 520 | | [sci]; a second to find |
| 1.4401, hot-rolled plate, to 75 mm | 8000 | 200000 | 0.3 | 16 | 220 | 520 | | [sci]; a second to find |
| EN AW-6082-T6, extrusion, to 5 mm | 2700 | 70000 | 0.3 | 23 | 250 | 290 | | [alu], [hyd], [vol]; ν a second to find |
| EN AW-6082-T6, extrusion, over 5 to 15 mm | 2700 | 70000 | 0.3 | 23 | 260 | 310 | | the same |
| 6061-T6, sheet, 0.26 to 6.32 mm | 2713 | 68300 | 0.33 | 23 | 241.3 | 289.5 | 186.1 | [h36], [vol]; α and shear a second to find |
| 7075-T6, sheet, 1.02 to 3.17 mm | 2796 | 71000 | 0.33 | 23.6 | 468.8 | 537.7 | 324 | [h37], [vol], [n7075]; α, yield, and shear a second to find |

- **EN 10025-2's thicknesses, not EN 1993-1-1's.** The Eurocode's table gives S355 one value, 355 and 490, up to 40 mm; the product standard, what a mill guarantees, drops to 345 past 16 mm and guarantees 470. The rows follow the product standard.
- **The two handbook rows are the across-the-grain values:** 6061-T6 sheet is 36 ksi along and 35 across, and 35 ksi is 241.3 MPa. Their moduli are 9.9 and 10.3 × 10³ ksi, to three figures.
- **6082's density** is 2,700 in EN 1999-1-1 (by [vol]) and in [alu], and 2.71 g/cm³ in [hyd], from a Swedish handbook of 1989. The standard's stands.
- **To follow under the same rule:** Ti-6Al-4V, EN-GJL-250 grey iron (no yield strength, since none is guaranteed), and, for printed parts, PLA, PETG, and ABS with density, modulus, and expansion alone. A printed part's strength is its print's, and the row's note says so.

**4.4 `library_differs`.** A warning, once a material, when the row its `library` names isn't in this Silico's table, or has a value the material leaves out or gives otherwise; it gives each both ways. A value the row itself leaves out isn't compared, so a shear strength typed from a data sheet raises nothing. Nothing is updated for the user. Taking `library` out (`set_field`, null) says the numbers are the user's own, and ends the warning. A joint's screw gets the same warning by the same rule.

Sources: [eca] https://eurocodeapplied.com/design/en1993/steel-design-properties · [spaw] https://spawacz.waw.pl/en/reference-tables/s235-s355-steel-properties/ (EN 10025-2) · [vol] https://volupe.com/support/material-properties/ (each value's standard and basis named) · [sci] Steel Construction Institute, *Design Manual for Structural Stainless Steel*, 4th ed. (P413), Tables 2.2 and 2.7 · [h36], [h37] MIL-HDBK-5J, Tables 3.6.2.0(b1) and 3.7.6.0(b1), as transcribed at https://kaspercalc.com/ · [n7075] NASA, *Aluminum alloy 7075 handbook* (density 2.80 g/cm³, expansion 23.6, 20 to 100 °C). [alu] https://www.alumeco.com/media/xl2h4dkf/6082-profiles.pdf · [hyd] https://www.hydro.com/globalassets/08-about-hydro/hydro-worldwide/austria/nenzing/alloy-data-sheets/hydro-en-aw-6082.pdf (both EN 755-2; expansion 23.1). [vol] copies [sci] for stainless and [hyd] for 6082's strengths, so each pair is one reading. [h36], [h37], and [vol] are separate readings of one handbook.

## 5. Refusals

Each is `invalid_input` but where it says `reference_broken`, found from the text alone, before any kernel call. Paths are `materials.<id>.<key>`, or `materials.<index>.id` for an ID malformed or used before; a material whose ID one before it has is named by its index, from 0, in every path of its own, so no path is two materials'. The document's own is `material`; a feature's is `material` with `feature` its ID. **No error code is added.** `{unit}` and `{value}` are M7.0's section 4's, extended: `a force`, `a torque`, `a stress`, else `a quantity in ` then `N^F mm^L deg^A`; and `2000 N`, `21 Nm`, `640 MPa`.

| Refusal | Message, and suggestion |
|---|---|
| A string where a force goes | `{path} is a string, not a force in newtons or an expression`; `write a number, such as 2500, or an expression starting with =, such as "=load / 4"` |
| A torque; a stress | `… not a torque in newton metres or an expression` (`21`, `"=torque * 0.9"`); `… not a stress in megapascals or an expression` (`640`, `"=limit / 1.5"`) |
| A string where only a number goes | `… not a density in kilograms per cubic metre`; `not a thermal expansion in millionths per kelvin`; `not a temperature in degrees Celsius`; `not an acceleration in metres per second squared` |
| An expression there | `{path} takes no expression: {why}`, as today's; `{why}` is `expressions have no mass or time`, `a temperature is a plain number, in degrees Celsius`, or `a material's values are facts, written as numbers` |
| A bare number beside a force | `"=load - 200" subtracts a number with no unit from a force at column 6`; `give the number its unit, as in 200 N` |
| A result with no unit, at a force | `"=n * 2" has no unit, and {field} is a force`; `give it a unit, as in "=(n * 2) N"; a fixed value can be the number alone, which is newtons` (`Nm`, newton metres; `MPa`, megapascals) |
| A word after a number that is a unit in another case | `"=2 n" can't be read at column 3: n where an operator should be`; `write N for newtons, or * before n to multiply by a parameter`. For `5 nm`: `write Nm for newton metres, or a length in mm; a nanometre is 0.000001 mm` |
| Rounding a torque | `"=round(a + b)" rounds a torque, which is held in N·mm and written in N·m`; `write round((a + b) / 1 Nm) * 1 Nm for whole newton metres` |
| A value out of section 3.2's range | `materials.s355j216.density must be above 0 and at most 100000 kg/m³, got -7850`; `write it in kilograms per cubic metre, such as 7850`. A number no `i64` holds, and `-0` where 0 is refused, in the same words, `got` as given |
| An ID malformed; a name where an ID goes | `materials.0.id "S355" isn't a material ID`; `material "S355J2" isn't a material ID`, `write the ID of one of the document's materials, not its name: …` |
| An ID used before, by a material or a feature | `id s355j216 is already the ID of materials.0 ("S355J2")`, at the later holder: a feature, where the two are a material and a feature, and the first such feature alone |
| A `name` past 64 bytes; a `source`, `library`, or `note` past 1,000 | `materials.{id}.name is 65 bytes, more than the 64 a material's name may be` |
| Any of the four empty | `materials.{id}.note is empty`; `leave note out, or write one` |
| More than 1,000 materials | `the document has {n} materials, more than the 1000 it may have` |
| `material` on a feature with a `base` | `h0000001 builds on f0000002, in a body that starts at b0000002, whose material is the body's`; `take h0000001's material out (set_field, null); the body's material is set on b0000002, which holds a6082t05 "EN AW-6082-T6"` (`which holds none`, where it does). Never to set this one there: the refusal is also what a `base` set on a feature that holds a material meets, and the body it would join keeps its own. Where its `base` is that start: `h0000001 builds on b0000002, where its body starts, and a body's material is set there` |
| `material` on a feature that makes no solid, a sketch or a plane | `s0000001 is a sketch, which has no body to give a material`; `take s0000001's material out (set_field, null), and set it on the feature a body starts at` |
| A `material` no material has | `reference_broken`, as an unknown parameter is, so its candidates come with it: `material zzzzzzzz isn't the ID of any material`; candidates the first five IDs, the suggestion giving their names. Said wherever the `material` stands, beside the refusal of its place |
| `materials` or `material` in an assembly | `an assembly holds no materials: its instances' bodies have their parts'` |
| Removing a material something names | one error a user, the part's first, then the features' in timeline order, each counted, its `parameter` `material` and its `feature` the user (null for the part), as `set_field` takes them: `b0000002's material is s355j216 "S355J2", so s355j216 can't be removed`; `give b0000002 another material, or null for the part's` (`for none` where the part has none; for the part, `set the part's material to another, or null for none`) |
| `set_field` with `feature: null` on another key of the header | `parameters isn't set with set_field`; the command that edits it, or `replace_text`. A path the gate gives, `materials.s355j216.density`: `give feature "s355j216" and field "density": a material's key is set by the material's ID`. A field the document hasn't: `the document has no field extent.length of its own` |
| `set_field` of a material's `id`; of a key it hasn't | `a material's id can't be set`; `add a material with the ID you want, and remove this one`. `a material has no field densty`, the candidates its keys |
| `set_field` or `remove_feature` of an ID nothing has | `the document has no feature or material zzzzzzzz` |
| `suppress_feature` or `move_feature` on a material, or a `before` that names one | `s355j216 is a material, which has no place in the timeline` |

## 6. Rebuilds, reads, and edits

- **`mass_properties`** gains four keys a body: `material` (an ID or null), `material_from` (`"feature"`, `"part"`, or null), `mass` in grams, and `mass_problem`. `mass` is null where the body has no material, or its material no density, and `mass_problem` is then the error a client can act on (section 8). The centre of mass stays right without one, since a body is one material. All four are the read model's own document's, so a published model of an older revision gives that revision's.

  The mass is worked out in integers: the volume's millionths of a mm³, as the fingerprint holds them, times the density's millionths of a kg/m³, over 10¹², rounded once to a millionth of a gram, ties to even. The densest material is a tenth of a gram a mm³, so a mass's number is at most a tenth of its volume's, and any volume a measure holds has a mass. The product of the two can pass an `i128`, since the gate bounds a length and never what a body's copies add up to (a kilometre cube mirrored twelve times into one of 12 km, at that density, is 1.728 × 10³⁸), so the volume's whole 10¹²s are multiplied apart from the rest of it: exact, and never past one.

  ```json
  {"feature": "b0000002", "volume": 36000, "area": 7800, "center_of_mass": [30, 20, 7.5], "material": "s355j216", "material_from": "feature", "mass": 282.6, "mass_problem": null}
  ```
- **`outline`** prints the materials after the parameters, in ID order, then the part's on a line of its own, and a body's own beside its feature, each ID with its name (`(?)` where no material has it). Each text has its own line, so an edit changes its line alone:

  ```
  materials
    a6082t05 "EN AW-6082-T6" density 2700, elastic_modulus 70000, …, tensile_strength 310
      source "EN 755-2; EN 1999-1-1"
      library "EN AW-6082-T6, extrusion, over 5 to 15 mm"
    s355j216 "S355J2" density 7850, …
      note "Certificate asked for"
  material a6082t05 "EN AW-6082-T6"
  b0000002 "Base" box position 0, 0, 0, …, material s355j216 "S355J2" | volume 36000 …
  ```
- **`diff`** gains `materials`, after `parameters` and before `changes`: each `{material, name, field, before, after}`, in the later document's ID order, then each removed, then the part's. `field` is null for a material added or removed, its `before` and `after` its place in ID order, from 0, or null; and `material` and `name` are null, with `field` `"material"`, for the part's. The order read means nothing, so a move is no entry. A feature's own is in `changes`, as any field is.
- **`undo` and `redo`** build their states from the document's head and its features, and today the head is kept only where there are parameters (`write::placed`). It's kept wherever it holds more than the bare one, or an undo would lose the materials. `text` and `replace_text` need nothing.
- **`set_field`** takes a material's ID as its `feature` (any key but `id`; null takes an optional one out), and `feature: null` with `field: "material"` for the part's. No other key of the header is set so.
- **`remove_feature`** takes a material's ID, refused while the part or a feature names it. It answers with `material`, the material as the document held it, which `add_material` takes back, and `feature` null; a feature's removal answers with `feature`, and `material` null. So a removed thing comes back under the key its `add_*` takes it by. `index` is then the material's place in ID order, from 0, as `diff`'s is.
- **`version`**'s limits gain `materials`: 1,000, as parameters have.

## 7. Tools

By the tool ruling: a tool for a new kind of thing, and for a noun's read. The bytes are counted from drafts of each one's name, description, and input schema, as the ruling's test counts them.

| Tool | Bytes | |
|---|---|---|
| `add_material` | 2,966 | Exactly one of `material` (values as the document writes them, `id` optional) and `library` (a row's name). A row is copied whole: name, values, `source`, and `library`; typed values are never merged with one |
| `materials` | 1,336 | Reads the document, waiting for no rebuild, as `parameters` does. Each material with its values (null where left out), `part`, `features`, `bodies`, and `library_differs`; and `unassigned`, the bodies with none |
| `library` | 779 | `table: null` lists the tables, `"materials"` gives the rows, each with a `material` shaped as `add_material` takes it. Takes no session. The bolted joint's screws, nuts, washers, and classes become tables of it, so they add no tool |
| **In all** | **5,081** | of 6,000 |

- **The allotment is new,** 6,000 bytes for materials and tables: three areas read materials, and charging one of them is arbitrary. `hole_sizes` stays as it is; folding it into `library` is a protected change for later.
- **`set_field` and `remove_feature`** each gain a sentence: 184 bytes and 13 (QM.2, whose `remove_feature` says its refusals once, in its schema). The list was 171,940 bytes with them. **`mass_properties`** says in its description that it gives the mass, in grams: 15 bytes (QM.3), so 171,955, under the 172,000.
- **`add_feature`** gains one shared property, `material`: 429 bytes in QM.1, 94 of them taken back from the words beside it, so 52,351 in all, under the 52,450 Fable allowed it. `Expression`'s description, in `add_feature`, `sketch_add`, and `add_parameter`, gains about 150 for the unit words. All three are held at their own bytes by the ruling, so each step waits for its trims or asks for the bytes by name.
- **In the server's `instructions`:** "A body's material gives its mass: add_material (a row of library's, or your own values), then set_field material on the part (feature: null) or on a body's first feature." (170 characters.)
- **Once** M7.5's tools and the first trim have merged (#774, #828): the list is 171,955 bytes with QM.1, QM.2, and QM.3 in it, of a ceiling of 172,000 ([m4.9-mcp.md](m4.9-mcp.md), *Size*), so this raises the ceiling by its own bytes, to 180,000 at most without the maintainer.

## 8. A body with no material

| | |
|---|---|
| Modelling, sketches, patterns, exports, `distance`, volume, area, centre of mass | as today: nothing asks |
| `mass_properties` | the body's `mass` is null, and why. SolidWorks weighs it at its template's density, 1,000 kg/m³ as shipped ([Javelin](https://www.javelin-tech.com/blog/2020/07/material-favourites-for-easy-access-in-solidworks/)), so a steel part reads an eighth of its weight; no default is ever used here |
| A bolted joint | says what it can: the fit, the grip, the preload a torque gives, the screw's stress. Each number that needs a plate's modulus, yield, or shear strength is null, naming the body and the key |
| A study | refused before it runs, naming each body and key it needs. A missing yield strength isn't one of them: it leaves the safety factor out |

The reason given with a null, a thread's stripping load here:

```json
{"code": "invalid_input", "message": "b0000001's material a6082t05, \"EN AW-6082-T6\", has no shear_strength, which a thread's stripping load needs", "feature": "b0000001", "elements": [], "elements_total": 0, "parameter": "materials.a6082t05.shear_strength", "cause": null, "suggestion": "set it with set_field (feature a6082t05, field shear_strength), from the material's data sheet", "candidates": [], "ranking": [], "advice": null}
```

**`mass_problem`** has the same shape, `candidates` empty. Its `feature`, which its message names, is the one the body starts at, since that's where a body's material is set, and as a study's needs have it (docs/design/simulation.md, 10.3); which body was read is the entry's own `feature`.

| | `parameter` | Message; suggestion |
|---|---|---|
| No material | `material` | `b0000001 has no material, which its mass needs`; `set one of the document's materials with set_field: the part's (feature null, field material), or this body's own, where it starts (feature b0000001, field material)`. Where the document has none, `add one, with its density in kg/m³, to the document's materials with replace_text, then set it with set_field: …`, until QM.4's `add_material` |
| No density | `materials.<id>.density` | `b0000001's material a6082t05, "EN AW-6082-T6", has no density, which its mass needs`; `set it with set_field (feature a6082t05, field density), in kg/m³, from the material's data sheet`. The unit is said because 7.85, a data sheet's g/cm³, is in the range too |

**What a study's deck is given** (fem.md, millimetres, tonnes, seconds): E and stresses as they are, a density of 7,850 kg/m³ as 7.85 × 10⁻⁹ t/mm³, an expansion of 12 as 1.2 × 10⁻⁵. Each is one division of an integer.

## 9. Tests

Each expected value comes from the row beside it, not from the code.

| What | Expected | From |
|---|---|---|
| `"=p * pi * (bore / 2) ^ 2 / bolts"`, 0.6 MPa, 80 mm, 4 | 753.982237 N | by hand: 240π |
| `"=2 kN / (10 mm * 5 mm)"` | 40 MPa | by hand |
| `"=0.2 * preload * d"`, 20 kN, 8 mm, at a torque | 32 N·m, 32,000,000 millionths | by hand |
| `1 psi`, `1 lbf`, `47674.04 kPa` | 0.006895 MPa (rounded at the field), 4.448222 N, 47.67404 MPa | the exact definitions |
| `2 N` with a parameter named `N`; `N * 2`; parameters named `psi`, `PSI`, `lbf`, and `Pa`, and `=psi * 2` | 2 N; the parameter twice; each still read | section 2.2 |
| `21 N m`, `2 n`, `5 nm`, `load - 200`, `round(T)`, a parameter named `Mm` | each refused in section 5's words, or M7.0's | |
| Every document in `tests/golden/` and every expression in `expression-reference.json` | byte for byte and bit for bit as before | the language only grows |
| 24,000 mm³ of 2,700; docs/ports/bodies.md's lower plate (#788), 35,078.934827 mm³ of 7,850; a cylinder of radius 5 by 10 of 7,850 | 64.8 g; 275.369638 g; 6.165376 g | by hand |
| Ties: 0.5 and 1.5 mm³ of 1 kg/m³ | 0 and 0.000002 g | ties to even |
| A body through a pad, a hole, a pattern, a fillet, each suppressed in turn | the start's material throughout | section 3.3 |
| Removing a box under a pad with a `base`; moving a pad before its chain's start; then 3.3's three steps back | `material` moved, in `material_moved`; the document byte for byte | section 3.3 |
| A `cut` and a `fuse` put into a steel body's chain with the steel as `tool` and aluminium as `base`; a pad's `base` taken away | aluminium, `material` moved by neither, each body in the reply's `materials`; `tool_material_dropped` for the `fuse` | sections 3.3, 3.4 |
| Undo and redo on a document with materials and no parameters | byte for byte | section 6 |
| A union, a cut, and an intersection of two materials | the base's; the warning for two of the three | section 3.4 |
| Each value of the library | its two sources' values in the test, typed from them and not from the table; 1.4301's 16 and 7,900 among them | section 4.2 |
| A material's density changed, on a kernel that counts calls | no call | section 3.5 |
| 1,001 materials; a material's ID a feature has; a name of 65 bytes; `density` 0, −1, `1e30`, `"7850"`, `"=rho"`; the rest of section 5's rows | each refused, naming the path | section 5 |

## 10. Protected changes

Listed, and **not made** here. Each lands with its step, approved there.

1. `document-schema.json`: `materials`, `material`, the material's definition, the feature's `material`; later the three new field types and `Expression`'s words.
2. `warning-codes.txt`: `tool_material_dropped` and `library_differs`, appended.
3. `commands/`: `mass_properties`; `set_field` (its `feature` or null, and the reply's `materials`); `remove_feature` (its `feature` or its `material`, and `material_moved`), `move_feature` (`material_moved`), and `add_feature` (`materials`); `diff`, `outline`, `check` (the warning codes), and `version`; and the new `add_material`, `materials`, and `library`, with their examples. For QM.5, every snapshot that holds `Expression` or `ParameterKind`: `sketch`, `sketch_add`, `add_feature`, `parameters`, `add_parameter`, `set_parameter`, and `remove_parameter`.
4. `tools.json`: the three tools and the widened words.
5. `tests/golden/materials.silico`, new. `tests/determinism/expression-reference.json` gains cases, and none changes.
6. **docs/design/m5.0-app.md**, A9: the way back's added step (section 3.3).
7. **ARCHITECTURE.md**, *Document model*: a sentence for materials, and in *Numbers in the file* one for the new types. The maintainer's to agree; no invariant changes. Not made with QM.1: the words are with him.

## 11. Steps

Each is one PR. 1 to 4 make materials whole; 5 waits for the first field that holds a force.

| Step | What | Done when |
|---|---|---|
| **QM.1** The block (built) | `Density`, `Stress`, `Expansion`; `materials` and both `material`s read, written, checked, outlined, diffed, and undone | Section 5's rows for them; the golden document; every golden before it unchanged |
| **QM.2** A body's material (built) | Section 3.3's rule; `set_field` and `remove_feature` on a material; `material` moved by an edit's re-linking; `tool_material_dropped` | Section 9's rows for bodies, edits, and booleans |
| **QM.3** Mass (built) | `mass_properties`' four keys | The masses by hand |
| **QM.4** The library and the tools | The table with every value's two sources; `add_material`, `materials`, `library`; `library_differs` | An agent, given only the server, sets two materials and reads the part's mass; the tools within their bytes |
| **QM.5** Forces, torques, and stresses | `Force`, `Torque`; the force exponent, the nine words, the three parameter kinds | Section 9's expressions, on both platforms, with the first joint or study field that takes one |

QM.4 needs section 7's room. The app gets nothing here: a material's dialog is a prototype the maintainer approves first.

## 12. Decided, and how to undo it

By Fable on 2026-12-24, on the options in the study and this draft, **the maintainer's veto open on each.** The rulings are in the decisions log whole.

| Choice | Undone by |
|---|---|
| **Section 1:** the units and six decimals; torque in N·m | before the first release, a `fmt` pass (a torque × 1,000 for N·mm); after it, a format version |
| **2.1:** force alone joins the algebra | a full system later changes no value; back to none only while no file has a force expression |
| **2.2:** nine words, by case, not reserved | adding one is free; taking one away isn't |
| **2.3, 2.4:** no lending, no rounding of a torque | relaxed at any time |
| **2.5:** `force`, `torque`, `stress`; no temperature kind | adding one is free; renaming one isn't |
| **3.1:** values in the document | `fmt` can drop the block before the first release |
| **3.2:** an ID and a name; the keys' names | the same: `fmt` rewrites; after it, a version |
| **3.3:** the part's material, overridden where a body starts | `fmt` can write the part's onto each start and drop it |
| **3.3:** `material` moved only when its holder goes, and `materials` in two replies (from the review, 2026-12-24; Fable's words had every re-link move it) | a rule of edits, free |
| **3.2:** an empty `source`, `library`, or `note` refused (from QM.1, 2026-12-24) | deleting the check: no file that checks holds one |
| **5:** its words, and a second material of one ID named by its index (QM.1) | words, free |
| **6:** the part's material and each text on lines of their own in the outline; `name` in `diff`'s entries (QM.1) | a reply's text and shape, free before the first release |
| **3.3:** a moved `material` said in `material_moved`, not in `rewired`; a removed material under `material`, not `feature` (QM.2, 2026-12-25) | a reply's shape, free before the first release |
| **5:** a `material` on a feature with a `base` refused in words that say where the body's is and what's there, never to set it there (QM.2, 2026-12-25) | words, free |
| **3.4:** the base's, with a warning | a rule of reads; refusing later would fail files that check today, so before the first release |
| **4:** the library, and `library_differs` | rows are data; a shipped row's name stays |
| **8:** `mass_problem` naming the feature the body starts at, in the words there (QM.3's own choice, 2026-12-27, not ruled on: Fable, approving the example that shows it, was unsure of it and didn't object; the maintainer's veto is open) | words, free |
| **7:** three tools in 6,000 bytes | free before the first release |

**Hardest to undo:** the units, the unit words, the material's key names, and the two `material` fields. **Fable is least sure of** the part's default, the format's first inherited value, against D6's "a document says everything it means"; torque in N·m; and refusing `load - 200`, which people used to a length's rule will type.

**Left open:** whether an assembly or a study may override a part's material (the simulation's design); whether `export` writes a material's name and density into STEP; whether Poisson's ratio below 0, which fem.md refuses, is a study's to refuse; conductivity and specific heat, which come with thermal studies; and whether a `copy` of a body (docs/ports/bodies.md, #788), which has an original and no `base`, brings its original's material.
