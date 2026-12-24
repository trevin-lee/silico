# STEP import, and several bodies in one part

**Status: proposed (2026-12-24). Nothing here is built, and it has no milestone number.** Where it falls in the order is the maintainer's to decide, with the coordinator; *Where it could go* gives the choices. ROADMAP.md's stage 1 names both halves, *STEP import* and *Multi-body booleans*, and docs/roadmap/freecad-import.md waits on the first. The questions it raised were ruled on by Fable (2026-12-24), the maintainer's veto open; `copy` is a proposal that waits on him, and what else he should see before a step starts is under *For the maintainer*. Its sources:

- **docs/ports/step-import.md** (#788), the import's port note: how FreeCAD 1.1.3 reads STEP, its fixes by hash, and what OCCT's reader does with 75 files, renumbered ones, and hostile ones, measured on GitHub's runners. Linux x86 and macOS ARM read all 75 the same, byte for byte.
- **docs/ports/bodies.md** (#788): what a document may already do with several solids, run over MCP; what SolidWorks, Fusion, and FreeCAD do beyond it; which gaps matter; and what a bolted joint needs of bodies.
- **ARCHITECTURE.md,** which fixes the outline: "Imported geometry is an `import` feature that references a STEP file committed next to the document"; no B-rep in a document (invariant 6); a feature can target any body (invariant 7).
- **docs/study/bolted-joints.md** (#786), whose smallest useful joint is between two bodies of one part.

**Goal:** a person in the app and an agent over MCP work with more than one solid, and with solids somebody else drew:

- two plates in contact stay two, are drilled through together, and say what they press on;
- a vendor's STEP file becomes a body: put where it belongs, sketched on where its faces are planes, filleted, cut from another;
- the file replaced by its next revision, each reference is found again by a rule the reply names, or fails loudly;
- the same document and the same file give the same bytes on every platform.

**Exit tests:**

- **Two plates over MCP,** a recorded session from its `spec.md`, as the bracket's is. A 60 × 40 × 15 block; a plate padded 10 on its top face with no `base`; two holes through both, ⌀9 above and ⌀6.8, 12 deep to a 118° point's shoulder, below, from one sketch, inside one transaction. By hand:
  - the bodies are 24000 − 405π = 22,727.654975 mm³ and 36000 − 2(138.72π + 11.56π·3.4/(3 tan 59°)) = 35,078.934827;
  - `interference` says they touch, on the block's top and the plate's bottom, over 2400 − 40.5π = 2,272.765498 mm²;
  - with a stand-in bolt, a ⌀8 shank 12 into the block under a ⌀13 head, it says the shank and the block overlap by 53.28π = 167.384057 mm³, and the head and the plate touch over 22π = 69.115038 mm²;
  - the plate thickened to 12 with the bolt left where it was, the head and the plate overlap by 44π = 138.230077 mm³.
- **A part somebody else drew, over MCP.** A STEP file holds a 60 × 40 × 10 plate with a corner at the origin and two ⌀6 holes, at (10, 10) and (50, 30): 24000 − 180π = 23,434.513322 mm³, its centre of mass at (30, 20, 5). It's imported, turned 90° about z, and shifted by (100, 0, 25), so its centre of mass is at (80, 30, 30). A ⌀20 × 5 boss is sketched on its top face at (80, 30) and joined: 24000 + 320π = 25,005.309649 mm³, centre (80, 30, 30.471139). The file is replaced by one whose second hole is at (45, 30): the volume is the same and the centre is at (80, 30.056537, 30.471139); the boss's sketch has found the top face again, though that face's own centre moved; the hole's wall stands on x = 70, y = 45; and a reference to the moved hole's edge is `reference_broken` with candidates.
- **Merges.** One branch replaces the file, another fillets an edge of the old one. `git merge` finds no conflict, and `silico check` fails the fillet by name. It never fillets another edge.
- **The oracle:** the volume, area, centre, bounds, and counts of every solid of AS1 (18), of FreeCAD's own test files, and of 32 of NIST's 33 files match FreeCAD 1.1.3's import. The 33rd is triangles, which FreeCAD brings in as a solid of −503,280.8 mm³ and Silico refuses. The 13 NIST files that state their own volume and meet it keep meeting it.
- **Hostile files:** every file in step-import.md's tables has the outcome written down for it before the reader is built: a structured error naming the feature, or the solids it should give. None reaches past its own worker.
- **Determinism:** every read is in the stress reference, byte for byte on both checked platforms.
- **By hand:** the maintainer designs a bracket for a motor whose STEP file he downloaded, recorded in a walkthrough.
- **Review:** the council approves with `/adversarial-review --milestone`.

## The order

**Bodies first, then the import.** The first two steps change no document and are what a bolted joint and an assembly start from. `move` comes before the import's commands, because an imported part that can't be put anywhere is of little use.

**The import's risks before its format.** Its worker's step settles whether a file reads to the same bytes on both platforms and what a hostile one does, and the census how often a vendor's file is refused. Only then does the document gain a name tied to what the reader gives.

**The app last,** from an approved prototype, as every milestone since M5.

**`copy` waits on the maintainer.** B6 is a proposal that would amend D2, a decision of his. D2 stands, nothing that depends on `copy` is built until he agrees, and no other step needs it (*What waits on `copy`*).

## Steps

Each step is one branch and one PR. **B** steps are bodies', **I** steps the import's. No two steps that add a naming scheme are in flight at once; each takes the number that's next when it merges.

| Step | Needs | Builds | Done when |
|---|---|---|---|
| **B1** Today's bodies, held by tests | Nothing | **No new behaviour.** Two plates as a recorded MCP session, `crates/silico-cli/tests/two_plates.rs`, from its `spec.md`. docs/mcp.md's workflow says how to drill through several bodies: one sketch, and a `hole` for each body with its own diameter and depth, inside a transaction, which saves both or neither. (The server's `instructions` gain a sentence only after M7.6 has put them in order.) | **By hand,** the exit test's two volumes, and: each hole's wall named `<hole>.hole.Face(G wall <sketch>.sketch.Vertex.<point>)`, stable, in both bodies at one point; that point moved, both walls' axes at its new place; the plate thickened, the bodies still 0 apart; the two joined, 57,806.589802 mm³; one ⌀9 hole through a union of undrilled ones, 60000 − 1012.5π = 56,819.137438 mm³, one body and one wall at each point; the 3MF with an object and the STEP with a product for each body. **Refused, in today's words:** a pocket that cuts its base in two, and a pad that misses it. **The sketch's face removed:** both holes fail, neither re-pointed. **The transaction:** the second hole refused and rolled back leaves the file as it was; `undo` with `to` takes both out |
| **B2** What touches, and what overlaps | B1; M7.5 merged, and the first trim of the tool list | **`interference`,** a read of the bodies, or of those named: each pair `apart` with the least distance, `touching` with each pair of faces and the area they share, or `overlapping` with the volume, and then any contact elsewhere said too, since plates pressed together may clash at a boss. It takes solids and where each stands, so an assembly's instances and a joint's screws can be given to it later. The published model or the current, cancellable, taking a slot; never a warning in `check`. **Measured first:** what the area two faces share costs in OCCT, and whether it's right on curved faces, by a general fuse of the two solids against a common of each pair of faces | **By hand,** the exit test's four pairs, and: a ⌀10.2 pin through a ⌀10 hole in a 20 mm plate, 20.2π = 63.460172 mm³; a ⌀10 pin through a ⌀10 one, touching over 200π = 628.318531 mm²; two boxes 0.01 apart; a box's edge on a face and a ball on one, touching over 0; a ball in a hollow, apart; a box inside another, its whole volume; a pair that overlaps in one place and touches in another, both; two faces nearer than the fuzzy value the reply states, and just past it. **FreeCAD 1.1.3:** each volume by `common`, and each area by its faces' common |
| **B3** `move`'s design | B1 | `docs/design/`: the fields, the gate, each refusal as an example, what a pattern may copy across it, and its name beside `move_feature`, which reorders the timeline. It says to the maintainer that a sketch on a moved face stays where it is within the face's plane, as F2 has it (docs/ports/bodies.md), since changing that later would change documents | The maintainer has seen the format |
| **B4** A solid turned and shifted, in the kernel | B3 | One request: a turn about an axis, by the polar pattern's functions, then a shift; its history every element one for one, as a draft's; the fake kernel's symbolic one | **By hand:** a 10 × 20 × 30 box from the origin, turned 30° about z, has its centre at (5 cos 30° − 10 sin 30°, 5 sin 30° + 10 cos 30°, 15) = (−0.669873, 11.160254, 15); turned 90° and then shifted 100 along x, at (90, 5, 15), which the other order wouldn't give; 6000 mm³ always. A turn of 360° and four of 90° give back the box, to what the design says. **Determinism:** in the stress reference |
| **B5** `move` | B4 | **The feature:** a `base`, which it consumes, a turn, and a shift, each number able to be an expression. Its elements keep their names, so it needs no naming scheme. Commands, MCP, `timeline`, and the reads take it as any feature | **A fillet on a moved box's edge** holds when the move changes. **A sketch on a moved face:** after a shift within the plane and after a turn about its normal, the sketch where it was; after a turn that tilts the face, its axis projected again, or refused as attacher.md has it. The same for a hole's points and a construction plane. **A pocket from before a move, copied by a pattern after it,** as the design rules, never in the old place. Two bodies joined, one moved. **FreeCAD 1.1.3:** the same placements |
| **B6** `copy`: a body moved and also kept. **Proposed, waiting on the maintainer; D2 stands** | B5; **the maintainer's agreement to amend D2** | `move` with `copy: true`, its base still a body. The copy's names are the pattern's whole-solid form under the move's own ID (`<id>.move.Face(S1 …)`), a naming scheme. **Four places in the code lean on a solid being consumed once,** and each gets its own rule: a pattern's chain, a suppressed feature's base passed through, the body a feature's solid is in now, and a feature inserted before a copy or a copy removed | A copy's fillet, and the original's, each on its own edge. One body cut from two. A cylinder split by a copy and two cuts, 500π each side. For each of the four: a pattern on the copy that copies a pocket of the original is refused; a suppressed copy leaves one body with the original's names; and an insert and a removal around a copy |
| **B7** A body cut by a plane | B1; its format seen by the maintainer | A `base`, a plane (an origin plane, a construction plane, or a planar face by name), and the side kept. The new face is named from the plane, which is a naming scheme if no role there is says it. Keeping both sides waits for B6 | **By hand:** the 10 × 20 × 30 box at z = 12, 2400 or 3600; at 45° through its lower 20 mm edge, 1000 or 5000; a ⌀20 × 10 cylinder through its axis, 500π. The two sides come to the whole. A plane that misses, that lies on a face, or that leaves the side in two pieces (S5), refused; a sketch on the new face holds |
| **B8** Several tools in one boolean | B1; its format seen by the maintainer | `cut`, `fuse`, and `common` with a list of tools, a new form of each that leaves today's documents as they are, and each tool a source in the names | **By hand:** three pins cut from a plate, as three cuts give. FreeCAD's five fixes for compound tools (docs/ports/booleans.md), each a test |
| **I1** The reader, in its worker | Nothing | **A read in `silico-step-worker`:** the file's bytes in, each solid's B-rep out, with its product's name, its elements' table, and a count of what isn't a solid; a fresh process each time; healing on, every parameter set in code. **Checked before the transfer:** every point's coordinates finite and within 10⁹ of the file's unit, no assembly that holds itself, and a length unit for each solid. **After it:** the solids the occurrences come to, no placement that scales or mirrors, what came of each solid the file states, and each one closed, valid, of a volume above 0, within a kilometre, no tolerance past 1 mm. The core's typed request, and the fake kernel's. No document, no command. **What a file with no angle unit does,** which a cone's half-angle would show; it's refused as one with no length unit is, if anything transferred reads an angle | **By hand:** a box in millimetres, inches, centimetres, and metres, 6000 mm³; three cubes; a pin, 1000π; a ball, 500π/3; a cube with 27 voids, 996,625; the plate. **The files' own volumes,** NIST's 13. **Every row** of the note's tables with the outcome written for it, among them: the three that hang and the two that crash, refused before the transfer; an assembly that holds itself, not 5 of its 18 solids; an open solid between two sound ones, which fails alone, the third still the third; the triangulated file. A named pipe that would hang a worker that opened it; environment variables that name other healing parameters, changing nothing. **Determinism:** every read, the four files that reach healing's address-keyed maps among them, in the stress reference on both platforms |
| **I2** The census | I1 | **No code:** the reader run on 50 files from vendors' libraries, none of them committed, and a note of what came: how many hold one solid; how many are refused, and for what; and on how many a flat face isn't typed as a plane, since Silico won't sketch on one (docs/ports/attacher.md) | Written into docs/ports/step-import.md. **If more than 5 of the 50 are refused as invalid,** or on more than 5 a flat face can't be sketched on, that goes to a ruling before I3: an invalid solid accepted by a field that says so, or faces planar to a tolerance |
| **I3** The import's design | I1, its bytes the same on both platforms; I2 | `docs/design/`: the fields as the note has them (`file`, `sha256`, `read`, `solid`); the digest and the names' spelling, whole, since both belong to the naming scheme; each file error's code and words; a save elsewhere; whether a file with one bad solid among many comes in without it; the commands' requests and results | The maintainer has seen the format, and said whether the reader must be shut in first |
| **I4** A path from a document to a file | I3 | **One walk from a document's directory to a path it names:** a workspace's rules for links, each part matched to its directory entry byte for byte, which `file::Workspace` doesn't do, and regular files alone opened. How far a path may lead is its parameter: an import's file is beside the document or below it, and an assembly's part goes where that plan says. The files a document names watched as the document is. No feature uses it yet | A file gone; a name in another case, found on neither platform; a link that leads out; `..`, an empty part, and a part that ends the path early; a named pipe, not waited on; a file replaced while it's read. The watch tells a change of an imported file from one of the document |
| **I5** The `import` feature | I4 | **`import`,** read, written, checked by the gate, and rebuilt; its names in the next naming scheme; its key the hash, the solid, and the STEP worker's identity. The file read and hashed at every rebuild, off the UI thread, cached or not. The cache keeps each read's table under its digest | **A fillet on an imported edge** and a sketch on an imported face hold through a rebuild and an edit upstream. **The file** gone, another's bytes, its line endings changed by git, a Git LFS pointer: each its own error, on the import, with what depends on it blocked. **`solid` 1 changed to 2** breaks every reference and moves none. **The digest:** two like faces that change places in the file change it; noise past the rounding doesn't. **Another reader's numbering** (a test's worker that gives the faces in another order) fails the import, and neither a save nor `fmt` clears it. **One read** serves three features, by the call record. An import in an untitled document fails, saying to save it. The scheme's proof document |
| **I6** The file replaced | I5 | **`replace_import`** and its tool: every import of the file at once, or those listed, all or none, in one undo step; the old read from the cache or from a file given, **taken only if its digest is the one stored;** each import's solid the only one, where both files hold one, or the only one the same, or the one the request gives; each stored name found by the note's two rules or left to break; the reply listing every name rewritten, by which rule, every one that wasn't, and every import of that file it left alone | **The merge** of the exit test, by `git merge`, and again where the file is the same and the reader isn't. **After a reader's renumbering:** with the old table cached, each name found; without it, and with the same file given as `from`, nothing matched, every reference broken, and said. **The plate with a hole moved:** 5 faces the same, the top and bottom as the only faces on their planes, the hole's wall not found, **and the rebuilt solid the new file's,** by its centre of mass. **The plate made longer:** 3, 4, and 1. **The same file renumbered:** every name, AS1's too, whose solids then come in another order. **Only its date changed:** no name rewritten. **NIST pairs:** `ctc_01` ap203 and rd, all 139 faces and every edge; `ctc_05` ap203 and ap242, 152 of 156; `ftc_09` rd and ap242, 76 of 158 by the first rule. **A solid that nothing is like, or two are, in a file of several:** the whole call refused, nothing changed, the new file's solids listed; the same call with the missing ones given goes through. **Two faces that could both be it:** neither. A name inside a pattern's copy's name rewritten. **Undo** after the file was overwritten: the document as it was, and the import failing, with both hashes |
| **I7** The import's command, and MCP | I6, B5 | **A command that imports a file:** a feature for each solid, named from its product, all in one undo step, and what was left out by kind. **A save elsewhere copies the files.** The caps in `version`. Its tool, docs/mcp.md's line (features on the part, then `move`; replace the file by the command), and one sentence in the server's `instructions`. **The done test,** a recorded session from its `spec.md` | **The exit test's second session.** Three cubes give three features, in the file's order. A file with two shells and no solid is refused, naming them. **A save to another directory:** each file at the same relative path; one already there and the same, left; one there with other bytes, the save refused whole and no file of it left behind; an import that was failing, named and not in the way |
| **I8** The oracle and the corpus | I5 | **Cases with a STEP file beside them,** built by Silico from the document and by FreeCAD 1.1.3 from the file, a fillet and a pocket on some. **`pixi run corpus`** reads its files through the `import`, and no longer through FreeCAD | **The exit test's oracle half.** The two NIST files whose own volume isn't met are recorded with their differences, and the triangulated one (`nist_ftc_08_asme1_ap242-e1-tg`) is refused |
| **I9** Bodies and the import in the prototype | I3, B2, B3 | Fusion's way in and SolidWorks' behaviour, in docs/design/m5-ui/: choosing a file and what came of it, an import whose file is gone, *Replace File* with the list of what was found and what wasn't; Move; a cut by a plane; Interference, its pairs lit in the canvas; and the Hole dialog with several bodies chosen: whether its holes are one press of Undo, which the core would then group for every client | The maintainer's approval, recorded there |
| **I10** Bodies and the import in the app | I6, I7, I9; in the GPUI app, the port's feature dialogs (docs/design/gpui-port.md) | The approved prototype, in whichever app ships then, in as many PRs as its parts need: the file copied beside the document, never over another; an untitled part saved first | **Through the app's own test platform:** the exit test's second session, by the UI alone, leaves the same text, but for its IDs; and the two plates' contact read from the canvas |
| **W** The walkthrough | I10 | The maintainer's motor bracket, by hand | His run, recorded |

B2 follows B1, and I1 can run beside either. B7 and B8 hold nothing up.

### What waits on `copy`

**D2 stands.** Its words, in docs/design/m2.1-document-format.md under *D2. What a document's result is*, which the maintainer accepted on 2026-10-13 with every recommendation there:

> every feature makes one solid. A feature that takes solids as inputs (a boolean's `base` and `tool`) consumes them, as SolidWorks' Combine consumes its bodies. The document's bodies are the solids no later feature consumes, in timeline order. A solid used as an input twice is an error (M2.2), since it's been consumed.

A copy takes a solid and doesn't consume it, so it needs D2 changed. Fable recommends it (docs/ports/bodies.md, *How it fits Silico*); it isn't Fable's to decide.

| | |
|---|---|
| **Waits** | B6 whole; a split that keeps both sides; one body cut from two; FreeCAD's *Keep Tools* |
| **Goes ahead without it** | B1, B2, I1 to I10, and B7 and B8 as the table has them. `move` itself (B3 to B5) consumes its base as D2 has it; it was ruled on together with `copy`, so it too waits for the coordinator's word. Of the import's steps only I7 needs it, for its done test's turn and shift |
| **If he says no** | A second body like the first is a second import of the same file and solid, a primitive or pad made twice, or one day an assembly's instance. Nothing else in the plan changes |

### The tool list

Each tool's name, description, and input schema sit in every agent's context. Fable's ruling of 2026-12-24 on that list gives this area about 6,000 bytes in all, 4,096 a tool, and 1,024 characters a description; no edit there is copied, and no tool switches on an `action`. By a draft of each schema, counted as the test counts it, `title`s and root descriptions left out:

| | Bytes | Step |
|---|---|---|
| `interference` (new) | 1,700 | B2 |
| the import's command (new) | 1,200 | I7 |
| `replace_import` (new) | 1,700 | I6 |
| `move` in `add_feature` | 600 | B5 |
| `copy` in it, if the maintainer agrees | 70 | B6 |
| a cut by a plane in `add_feature` | 350 | B7 |
| a list of tools in `cut`, `fuse`, and `common` | 230 | B8 |
| **All** | **about 5,850** | |

`import` isn't a type `add_feature` takes: its command works out the hash and the digest, which an agent can't. Everything else is done by the edits there are: `set_field` on a move's numbers or a name, `remove_feature`, `suppress_feature`, `undo`. The drafts are drafts; each step gives its real figure, and what goes past 6,000 needs a ruling.

## What a bolted joint takes from this

The maintainer asked for bolted joints native to Silico (2026-12-24). The joint is docs/study/bolted-joints.md's to design; this is what it can count on, and from which step.

| It needs | From | |
|---|---|---|
| Two bodies in contact that stay two | **Today;** held by B1 | A pad joins only the `base` it names |
| One hole through several bodies, each body's walls named, each its own size | **Today;** held by B1 | A hole for each body on one sketch, which does what SolidWorks' *Feature Scope* and *Hole Series* do between them |
| The lower hole's depth from its own body's face | **Not here, and in no step** | A depth is measured from the sketch's plane, so an expression adds what lies above (`"=top_t + 12"`). Fable left a start at the base's face for later, as a new form of `extent`; the joint's study calls it a cost to settle first, so the joint's design may ask for it |
| Which bodies a screw passes through, and how much of each | **Today** | Each wall's axis and ends, in `elements` |
| What's pressed together, over what area, and what runs into what | **B2** | A screw's thread in its own tapped hole overlaps on purpose: `interference` reports it, and whoever knows of the joint says why |
| Fasteners nobody modelled | **The joint itself** | Fable's direction is that they aren't bodies: a body is what a feature the user made leaves, and nothing may build on a screw. They're worked out from the joint and listed apart in every read and export. The joint's study recommends the same and puts the question to the maintainer, so it's his. B2 takes any solid with its place, so a screw can be checked without being one |
| A plate that's a vendor's part | **I7, B5** | Its holes are faces with names like any other |

**So the smallest joint waits for no step here.** B1 is worth having first, since it's what turns "this works" into "this keeps working"; B2 gives the joint its contact area and its clashes.

## What earlier milestones leave

- **The STEP toolkits are linked already.** `silico-step-worker` is a process of its own with nothing in it but STEP's code, started for each export; the kernel's worker stays as it is.
- **A frame can carry a file.** The worker protocol's blobs share their bytes between copies; whether a hundred-megabyte file goes over well is I1's to measure.
- **Nothing in the core follows a path written in a document.** `file::Workspace` has the walk and its rules for links, for paths a client gives; `file::opened_and_read_io` refuses what isn't a regular file, and stops past 64 MiB. Neither matches a name's case byte for byte.
- **References already wait on a solid that's built.** A sketch on a face is placed in rounds (`face_plane`), and a fillet's edges are found in the base's map, so an imported solid's faces need names, and to be planes: a STEP file may hold a flat face as a B-spline, which Silico won't sketch on (docs/ports/attacher.md). I2 counts them.
- **The whole-solid copy has its name form** (N10, `S1`), a polar pattern's angles their functions, and `Op::Translate` keeps an element map through a shift. A turn of one solid is new.
- **The tool list is at its ceiling** (*The tool list*): 168,000 bytes on main, 179,870 of 180,000 with M7.5's tools (#774). `add_feature` alone is about 52,000, which is why there's no command that takes a list of features. B2's tool waits for the first trim, which takes out about 9,600.
- **The FreeCAD import's outline** brings each stored shape in "as the topology they are", through this `import`. This one brings solids alone, so what isn't one is left out there too, and reported, until that plan is detailed.
- **`corpus`** has FreeCAD read each STEP file and hands Silico the B-rep, which is why Silico's own reading was never tested.

## Where it could go

| | For | Against |
|---|---|---|
| (a) **B1, B2, and I1 now, beside M7;** the rest when M7's review is done, before the assembly | None of the three touches the document, so none crosses M7's work in it. They settle the import's largest unknowns early, and give the bolted joint and M8 what they share | Two milestones open at once, which M6 and M7 have been too. B2 adds a tool and a command to the contract, and shares M7.5's and M7.6's files for both; I1 adds to the stress reference: both need the maintainer before they merge |
| (b) All of it after M7, before the assembly | One thing at a time. An assembly of parts nobody can import holds only what was drawn in Silico | The joint and the assembly plan each wait, or build `interference` and the path walk themselves |
| (c) After the assembly | The assembly is the greater gap against the others | The FreeCAD import waits longest; vendors' parts are what most assemblies are made of |

**Recommended: (a).**

## Risks

| Risk | What would show it | Then |
|---|---|---|
| **An element's number belongs to the reader as much as to the file.** Healing splits edges, so an OCCT upgrade may renumber a file whose hash hasn't changed | The digest in every name (I5); the reads in the stress reference (I1) | Every reference on that import breaks, loudly. A machine that built it before the upgrade can match them again (I6); a clean clone can't, and they're picked again by hand |
| **Vendors' files are refused too often,** or their flat faces can't be sketched on. Every file measured is NIST's or FreeCAD's | I2's census | An invalid solid accepted by a field that says so, the way back Fable left open; faces planar to a tolerance |
| **A sketch on a moved face stays put** when the move changes within the face's plane, one valid solid with no error | It's F2's rule, so it's certain | Said in docs/mcp.md: features on a part first, its move last. A sketch dimensioned to an edge would follow, and is later work |
| **A stranger's document runs OCCT's STEP parser** as soon as it's opened, over MCP too | It's how the feature works | A worker with no files and no network. Whether the feature may ship before that is the maintainer's |
| **Healing walks maps keyed by address** | The files that reach them, in the stress reference | Patched as OCCT's other such maps were, or the import waits |
| **A new exporter's file matches a third to four fifths of its faces,** or none if the part was turned | 34 pairs of NIST's files: measured | Said in the reply. References break and are picked again |

## For the maintainer

1. **Where this goes in the order** (above).
2. **`copy`** (B6), which would amend D2, his decision. Until he agrees D2 stands and B6 isn't built.
3. **A name with a digest's first digits in it** (I3, I5). ARCHITECTURE.md says "Names stored in files are human-readable. No opaque hashes." The digits are the start of the feature's own `read`, which it states in full. The other form, a count of the reads, is readable, and two branches can both raise it to the same number.
4. **The rest of the format:** `move` (B3), a cut by a plane (B7), several tools (B8), and the import's fields (I3).
5. **Whether the read worker must be shut in** (no files, no network) before the feature ships: opening a cloned document would run OCCT's STEP parser on its bytes.
6. **Repositories grow by every STEP file replaced.** "No LFS" was written of documents. The recommendation is to keep it, and to say in the import's reply how large the file is.
7. **Whether a joint's screws are bodies,** which the bolted joint's study asks him; this plan assumes they aren't, and only says so.
8. **Protected files:** I1, B4, and I8 add to the stress reference or the oracle's cases, and B2 may add to the oracle's measures; B2, B5 to B8, I6, and I7 to the command contract and the tool list.

## Decided

Fable, 2026-12-24, on the maintainer's behalf, his veto open on each: the import's eleven rulings are in docs/ports/step-import.md and the bodies' seven in docs/ports/bodies.md (`copy` among them a recommendation alone), each under *Decided*, with what was turned down. On this plan:

- **The order above,** bodies first and the import's worker before its document.
- **A design comes to the maintainer before any step that adds to the format:** B3, I3, and one for each of B6, B7, and B8.
- **A copy's names are ruled on before they're built,** if they are.
- **A name's digits come from the digest of the read,** not from the file's hash, and an old read counts only if its digest is the one stored (ruled again after the review).
- **No command that takes a list of features.** Options: a command and its tool, its features' schema left to `add_feature`'s; a command with no tool; `add_feature` taking a list; none. Two holes in one transaction are saved together or not at all, and the import's own commands each make one undo step. A list can be added later without changing anything.
- **`replace_import` takes every import of a file at once,** and never pairs solids by the best match: the only one, the only one the same, or given.
- **If the two platforms read a file differently,** the import stops after I1, its numbers unfit for names, with healing kept and OCCT patched; the bodies' steps go on.
