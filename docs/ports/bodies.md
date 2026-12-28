# Bodies: several solids in one document

What a document may already do with more than one solid, what SolidWorks' multibody parts, Fusion's bodies, and FreeCAD do beyond it, and which of the gaps matter. ROADMAP.md lists "Multi-body booleans" with nothing said of them; the steps that close the gaps are docs/roadmap/import-and-bodies.md's.

**Status: a study.** Fable ruled on the questions it leaves (2026-12-24); *Decided* gives the rulings, those that fix the format marked for the maintainer's veto.

SolidWorks is cited from its 2026 online help (read 2026-12-24; its text is in each page's embedded data, so a page that looks empty isn't), Fusion from Autodesk's help, and FreeCAD from 1.1.3 (tag `1.1.3`).

## What Silico has

A document's bodies are the solids no later feature consumes, in timeline order (docs/design/m2.1-document-format.md, D2, the maintainer's decision). Every feature that makes a solid makes exactly one, and takes the solids it's built on out of the list. So several bodies need no switch and no state:

| In Silico | How |
|---|---|
| A second body beside the first | A primitive, or a pad, revolve, loft, sweep, or helix with no `base` (docs/design/m3.6-sketch-features.md, "A first pad has no base. SolidWorks' *Merge result* and FreeCAD's body tip do the same with state the file can't diff") |
| Any solid as a feature's target | `base` names a feature, whichever body it's in (invariant 7) |
| Union, subtract, intersect | `fuse`, `cut`, `common`: one `base`, one `tool`, both consumed (docs/ports/booleans.md) |
| One sketch in several bodies | A sketch is used, not consumed (S2), so any number of features may take it |
| Each body named, hidden, measured, exported | A body goes by its last feature's name; `mass_properties`, `export`'s `bodies`, a STEP product each |
| A body taken out | Its feature suppressed (`suppress_feature`) or removed |

**What's refused, by D2:**

- a feature whose result comes apart: a pad that misses its base, a pocket that cuts it in two, a union of solids that don't touch (S5: `kernel_failed`, "makes 2 solids … not one", or "cuts its base … in two");
- a pad or revolve of several regions (M3's decision 3, "refuse … until multi-body features exist");
- a pattern's copies off their base (docs/design/m6.0-patterns.md, decision 6);
- one solid used twice (`invalid_input`, naming its consumer).

## What the others have

| | SolidWorks | Fusion | FreeCAD 1.1.3 |
|---|---|---|---|
| **A second body** | *Merge result*, on bosses: "Merges resultant body into an existing body if possible. If not selected, the feature creates a distinct solid body" [extrude] | *New Body*, an Operation beside Join, Cut, and Intersect [extrude-f] | A second `PartDesign::Body`, or a `Part` object; or one body that holds several solids: `AllowCompound`, on by default since `406c3ba42c` (2025-09; the option from `f8c47b55cb`, `3f2d5b83b5`, 2024) |
| **A result in pieces** | Each piece is a body. *Bodies to Keep* asks which, for a cut [keep] | Each piece is a body | One feature's compound; with `AllowCompound` off, "Result has multiple solids" (`FeatureBoolean.cpp:158-163`) |
| **Which bodies a cut cuts** | *Feature Scope*: *All bodies*, new ones included at each rebuild, or *Selected bodies*, with *Auto-select* [scope] | *Objects To Cut*: those visible when it was made, or those visible now [extrude-f] | The body it's in |
| **Union, subtract, intersect** | *Combine*: Add and Common take any number of bodies, Subtract a main body and any number to subtract [combine] | *Combine*: a target, any number of tools, *Keep Tools* | `Part::MultiFuse`, `MultiCommon`; `Part::Cut` with one tool; `PartDesign::Boolean` with any number |
| **Move or copy a body** | *Move/Copy Bodies*: "move, rotate, and copy solid and surface bodies, or place them using mates and equations" [move] | *Move/Copy* | Every object's `Placement`; `Part::Feature` copies, links |
| **Cut a body apart** | *Split*, by planes, faces, sketches, or surfaces; each piece kept, saved to a part, or consumed [split]. *Cut With Surface* keeps one side of a surface or plane [surfcut] | *Split Body*: "divide a solid body into two solid bodies" by a profile, face, plane, or body [split-f] | `Slice` (`BOPTools/SplitAPI.py`, a general fuse), and *Slice Apart*: a `CompoundFilter` for each piece, chosen by **its number in the compound** (`CompoundTools/Explode.py`, `items = str(i)`) |
| **Leave a body out** | *Delete/Keep Body*, a feature, "useful in working with multibody parts with multiple configurations" [delete] | *Remove*, a feature in the timeline [remove] | The object isn't in the body |
| **Folders, colours, materials by body** | *Solid Bodies*, and each body's own | The browser's *Bodies* | Each object's |

[extrude]: https://help.solidworks.com/2026/english/SolidWorks/sldworks/r_extrude_propertymanager.htm
[scope]: https://help.solidworks.com/2026/english/SolidWorks/sldworks/r_feature_scope_multibody_parts.htm
[keep]: https://help.solidworks.com/2013/english/solidworks/sldworks/hidd_select_body.htm
[combine]: https://help.solidworks.com/2026/english/SolidWorks/sldworks/c_combine_bodies.htm
[move]: https://help.solidworks.com/2025/english/SolidWorks/sldworks/t_move_copy_bodies.htm
[split]: https://help.solidworks.com/2026/english/SolidWorks/sldworks/HIDD_DVE_FEAT_SPLIT.htm
[surfcut]: https://help.solidworks.com/2026/english/SolidWorks/sldworks/hidd_surf_cut.htm
[delete]: https://help.solidworks.com/2026/english/SolidWorks/sldworks/HIDD_DVE_FEAT_DELETE_BODY.htm
[extrude-f]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-REF-EXTRUDE.htm
[split-f]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-SPLIT-BODY-SOLID.htm
[remove]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-REMOVE.htm

SolidWorks says what the techniques are for: bridging (rim and hub first, the spokes between them after), local operations (a shell on one body, not another, before they're joined), symmetry, tool bodies, and intersection ([Multibody Overview](https://help.solidworks.com/2026/english/SolidWorks/sldworks/c_Multibody_Overview.htm), [Modeling Techniques](https://help.solidworks.com/2026/english/SolidWorks/sldworks/c_Modeling_Techniques_folder.htm)). **Silico can do every one of those today:** each is a second solid with no `base`, features on it by its own ID, and a boolean at the end.

## The gaps, and which matter

**1. Move or copy a body. It matters most.** Nothing in a document moves a solid. A primitive has a `position` and no rotation; a pad follows its sketch. An imported part comes at its file's own coordinates, so without a move it can't be put anywhere, and a vendor's motor can't be cut from a bracket. Copying, with the original kept, is also what *Keep Tools*, a subtraction of one body from two, and both halves of a split need, since a solid is consumed once. The kernel has the pieces: `Op::Translate`, and `Placement`'s rotation and mirror in the copies boolean.

**2. What touches what, and what overlaps. It matters as soon as there are two bodies.** Nothing says that two bodies overlap: the stand-in bolt below ran 2 mm into the plate and `check` had no word for it. A bolted joint, an imported part put in place, and a study of two parts pressed together all start from this question.

**3. Cut a body with a plane, keeping a side. It matters.** A pocket through all does it for a plane a sketch can be drawn square to, clumsily, with a sketch drawn larger than the part. Moulds, two-part prints, and sectioned vendor parts want a plane and a side.

**4. Which bodies a cut cuts. Nothing is missing.** Silico's pocket or hole names its one base, which is SolidWorks' *Selected bodies* with one selected. *All bodies* and Fusion's visible ones change what a file means when a body is added or hidden, so the file couldn't be read alone. A cut through two bodies is two features of one sketch (S2), made in one transaction.

**5. Results in pieces. It matters less than it looks.** With 1 (its copy) and 3, a part is split by copying it and cutting each copy, every solid still one feature's. What's left is a pocket that cuts its base in two, refused with a message that says so. Letting one feature make several solids would touch everything that takes a feature's ID to mean a solid: `base`, `tool`, `edges` (a name starts with its feature's ID), fingerprints, the element map, patterns' chains, the timeline's edits, `export`'s bodies, the app's rows. And it needs a name for each piece that survives an edit, which FreeCAD's number in a compound doesn't, and which SolidWorks solves by asking again.

**6. Several tools in one boolean. It's a convenience.** Three pins cut from a plate are three cuts. One boolean of them all is faster, and sometimes right where a chain isn't; FreeCAD's fixes for compound tools (`27c9c9d0ac`, `648bb8f5e4`, `f8f525e62d`, `abacccb690`, and on **main** `c664e93bf4`, docs/ports/booleans.md) come with it.

**7. Patterns of bodies as bodies. It can wait** for the assembly, where a repeated part belongs. A joint's repeated fasteners aren't bodies (*Decided*, 3).

**8. Delete or keep a body. It isn't needed.** A body nobody wants is a feature nobody needs: it's removed or suppressed. SolidWorks' use for it is configurations, which Silico doesn't have.

## What a bolted joint needs from bodies

The maintainer asked for bolted joints as something native to Silico (2026-12-24); docs/study/bolted-joints.md studies them, and the joint is that study's to design. Its earliest useful form is probably a joint between two bodies of one part, so this section says exactly what it needs of the bodies under it, and whether that's here.

Everything below marked *run* was run on Silico at `9a2ee33d`, over MCP, on 2026-12-24. The document (*Experiments*): a 60 × 40 × 15 block; a sketch on its top face, padded 10 with no `base`; a sketch of two points on the pad's top; a hole ⌀9 through all of the pad; a hole ⌀6.8, `"=top_t + 12"` deep with a 118° point, in the block, from the same sketch; and a stand-in bolt, a ⌀8 cylinder and a ⌀13 one, joined.

| The joint needs | Today | What's missing |
|---|---|---|
| **Two bodies in contact that stay two** | **Here** *(run)*. Nothing joins solids but a feature told to: a pad joins only the `base` it names. The two plates are two bodies, 22,727.654975 and 35,078.934827 mm³, by hand 24000 − 2·π·4.5²·10 and 36000 − 2·(π·3.4²·12 + π·3.4²·(3.4/tan 59°)/3). The faces between them are 0 apart (`distance`), each with its own name | Nothing says that two bodies touch, or where. `common` of the two is refused as empty, in words that ask for more overlap |
| **They stay in contact through edits** | **Here** *(run)*, when the upper is sketched on the lower's face: the upper plate thickened from 10 to 12 still sits on the lower, and its holes and the lower's follow | A body placed by numbers, a primitive or an import, stays where it was. The stand-in bolt did: its head ended 2 mm inside the plate, with no word |
| **One hole through several bodies, each body's walls named** | **Here** *(run)*, as a hole feature for each body on one sketch, since a sketch is used, not consumed (S2). At the point `e0000001` the walls are `h0000001.hole.Face(G wall s0000001.sketch.Vertex.e0000001)` and `h0000002.hole.Face(G wall s0000001.sketch.Vertex.e0000001)`, both stable. Both stand on one point, so moving it moves both (by construction; not run) | The lower hole's depth is measured from the sketch's plane, so an expression has to add what lies above it (`"=top_t + 12"`) |
| **A size for each body** | **Here:** each hole has its own diameter, head, and extent, and `hole_sizes` has the clearance and tap drills | Nothing |
| **Which bodies a bolt passes through, in order, and how thick each is** (the grip) | **The facts are here** *(run)*: each hole's wall has its axis and radius in `elements`, and its rims their places, so the walls on one axis, in order along it, are the stack | Nothing in the kernel. Working the stack out is the joint's |
| **What's in contact, and how much** (the faces pressed together, and their area) | Not here | The `interference` read below |
| **Fasteners as bodies the user didn't model** | Only as features the user would see: a primitive, a revolve, an import. By D2 each is one feature, so 8 bolts, 16 washers, and 8 nuts are 32 rows | A rule for solids a feature brings that nothing may build on: *Decided* |
| **A fastener that follows its hole** | Not here: nothing places a solid by reference | The joint's own feature can place what it brings from the hole's names, as a hole places its tool from a sketch's points; a general *place by reference* is later |
| **Threads that overlap on purpose** | A ⌀8 shank in a ⌀6.8 hole shares 167.384057 mm³ with it *(run)*, by hand π(4² − 3.4²)·12 | `interference` has to say what overlaps and leave the reader to know why. SolidWorks puts fasteners' in a folder of their own |
| **Export** | **Here** *(run)*: the 3MF has an object a body and the STEP a product a body | Nothing: `export`'s `features` leaves a body out by naming the rest |

**A union isn't a way round it.** Joining the plates first and drilling once *(run)* gives one body, one wall through both, and no face between them: nothing for a joint to press on.

**SolidWorks has both forms of the hole.** *Feature Scope* sends one hole of one size through the bodies chosen. For a bolted stack it has *Hole Series*, in assemblies: a hole in each part, the first, the middle ones, and the last each with its own specification, which is what a clearance hole over a tapped one needs. Fusion's fasteners sit on "a circular edge, a cylindrical face, a sketch point", and take their size from it ([Insert Fastener](https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-INSERT-FASTENER.htm)). SolidWorks' interference check has *Include multibody part interferences*, *Treat coincidence as interference*, and *Create fasteners folder*, which sorts by a property each fastener carries. (Hole Series and the interference options were read from search excerpts of SolidWorks' help, 2026-12-24, not from the pages, which wouldn't load.)

## How it fits Silico

**D2 and S5 stay as they are:** every feature makes one solid, and one that would make two is refused. The table above is why: bodies in contact, a hole through each, sizes of their own, and names that say whose wall is whose all come from it already. What's added:

- **`interference`,** a read over the model's bodies, or those named. For each pair: *apart*, with the least distance; *touching*, with each pair of faces in contact by name and the area they share; or *overlapping*, with the volume they share. It judges touching at the booleans' own fuzzy value, which the reply states, and it's never a warning, as SolidWorks runs its check when asked. It takes solids and placements, so docs/roadmap/m8-assembly.md's `interference` over instances is this read, built once. The kernel has the distance and the common; the area two faces share is new.
- **Nothing for several holes at once but words.** Inside a transaction, a hole for each body is saved with the others or not at all, and `undo` to the revision before takes them all out; the server's instructions gain a line that says so. A command that takes a list of features was weighed and turned down (*Decided*, 7). Whether the app's Hole dialog with several bodies chosen is one press of Undo is decided with its prototype.
- **`move`,** a feature that takes a solid as its `base`, turns it about an axis, and then shifts it, each number able to be an expression. It consumes its base, as D2 has it, and every element keeps its name, as a draft's do, so it needs no naming scheme.
  - **A sketch on a moved body's face doesn't follow it within the face's plane.** A face sketch's origin is the global origin's projection onto the plane, and its x a global axis (docs/ports/attacher.md, F2), so a body shifted along its top face, or turned about that face's normal, leaves a sketch on it where it was, with no error. That's so today of a box whose `position` changes. What's drawn on the body first goes with it: features first, `move` last. A sketch that follows needs edges to be dimensioned to, which would come later without changing any document.
- **`copy`, a proposal waiting on the maintainer. D2 stands until he agrees.** With `copy: true`, a `move` would leave its base a body too. *Keep Tools*, a subtraction of one body from two, and both halves of a split all need it, or one like it. It breaks D2, whose words are (docs/design/m2.1-document-format.md, *D2. What a document's result is*, accepted by the maintainer on 2026-10-13):

  > every feature makes one solid. A feature that takes solids as inputs (a boolean's `base` and `tool`) consumes them, as SolidWorks' Combine consumes its bodies. The document's bodies are the solids no later feature consumes, in timeline order. A solid used as an input twice is an error (M2.2), since it's been consumed.

  - **What it would change:** a copy's `base` is an input that isn't consumed, so a solid may be used by a copy and consumed once by another feature. Nothing else of D2 moves.
  - **Its names:** the pattern's whole-solid form under the move's own ID (`…move.Face(S1 …)`, N10), never the bare names, since one name must not find two faces. That's a naming scheme.
  - **What leans on D2 in the code today,** each of which would need its own rule and test: a pattern's chain, which is one line (`document/pattern_gate.rs`); a suppressed feature passing its base through (`document/suppression.rs`), which would leave the original's names on two bodies; finding the body a feature's solid is in now (`live_body`, `recompute.rs`); and a feature inserted before a copy, or a copy removed (`document/chain.rs`).
- **A cut by a plane,** a feature with a `base`, a plane (an origin plane, a construction plane, or a planar face by name), and the side kept. It isn't called `trim`, which is a sketch's edit here and a surface's in SolidWorks.
- **Later:** several tools in one boolean; a hole whose depth starts at its base's own face; placing by reference, face on face and axis on axis.

What was turned down, and why: a hole with several `bases` and a solid for each (it breaks "a feature's ID is one solid" for a form that can't give each body its own size); a group in the document that ties holes together (parameters already share a size); a placement on the import alone (it leaves every other body where it is).

## Decided

Fable, 2026-12-24, on the maintainer's behalf; his veto is open on each. Logged in the decisions log.

1. **One hole through several bodies is a hole feature for each,** on one sketch's points. No format change. A test pins what the table above shows.
2. **A hole's depth stays measured from its sketch's plane.** A start at the base's own face is a later, additive form of `extent`. Until then a head cut in a lower body is cut in the air above it.
3. **A joint's fasteners aren't bodies.** The joint is a feature that makes no solid a later feature can take, as a sketch or a plane makes none. What it brings is worked out from its fields and references and never stored, listed apart from the bodies in every read and export, so no list of bodies changes meaning. This is a direction for the joint's design, not a format: their names, fingerprint, and default in exports come back for a ruling with it. The other way, a feature a fastener, is D2 as it stands and 32 rows for a joint of 8.
4. **`move`. FORMAT, for the maintainer's veto.** Its rotation goes through the polar pattern's own functions, from the document's integers. A sketch on a moved face stays by F2. **`copy` is a recommendation, not a ruling:** it amends D2, which is the maintainer's, so nothing of it is built until he agrees.
5. **`interference` as above.** A read, cancellable, taking a slot, on the published model as the other measures are.
6. **S5 stays.** A cut keeps one side; splitting a part, by a copy and a cut of each, waits with `copy`. The cut's type word is FORMAT when it's built.
7. **No command that adds several features.** A transaction already saves them together or not at all, `add_feature` takes an ID the caller chose so one can name another, and what an agent is sent of the tools is at its ceiling (168,000 bytes at this writing, 180,000 at most), with `add_feature` alone about 52,000. It can be added later, changing nothing.

## FreeCAD's tests

- `PartDesignTests/TestBoolean.py`: `testBooleanFuseCase`, `testBooleanCutCase`, and `testBooleanCommonCase` are ported (docs/ports/booleans.md).
- `tests/src/Mod/Part/App/TopoShapeExpansion.cpp`, `makeElementSlice`: a slice's section and its names. Silico makes no sections.
- Slice, Slice Apart, Boolean Fragments, and XOR have no test in FreeCAD's tree for what they build. Expected values for a cut by a plane are worked by hand.

## From FreeCAD's history

| Commit | What it fixed | For Silico |
|---|---|---|
| `f8c47b55cb`, `3f2d5b83b5` (2024-05), `dfafbfb040` (2024-09), `406c3ba42c` (2025-09, #23596) | A body may hold several solids: an option, every feature recomputed when it changes, then the default | Silico keeps one solid a feature (S5) |
| `e3246e13a0` (2024-10) | Tests written for the one-solid rule switched the option off to pass | The rule's behaviour changed under a preference; Silico's is in the format |
| `68077de39b` (2025-08, #23151) | Slice and the split tools gave pieces no names | Each feature here names its elements from its history |
| `69498be228` (2025-11, #25293) | Slice Apart failed on a slice inside a container | None: no containers |
| `0460563da0` (2023, #9549) | A fuse of objects inside an `App::Part` used their global places | A solid's place is in its geometry |

## Experiments

- **Two plates over MCP** (2026-12-24, GitHub's `ubuntu-24.04`, a temporary branch since deleted): the document of *What a bolted joint needs*, opened through `silico serve`, then the upper plate thickened, the plates joined, the bolt and the lower plate intersected, the plates intersected, one hole drilled through a union, and both exports. Each number marked *(run)* is from it. A pattern of one plate's holes was tried too and refused for a field the script left out, so patterns weren't run.

## Not verified

- SolidWorks' Hole Series and interference options: from search excerpts of its help, not the pages.
- What an area shared by two curved faces costs or gives in OCCT: the first thing `interference`'s step measures.
- Where SolidWorks leaves a sketch on a face of a body that's then moved.
- A hole's sketch on a face of a body that a later edit removes, with a second body's hole on the same sketch: by the rules it's `reference_broken` for both; no run shows it.
