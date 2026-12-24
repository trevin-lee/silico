# STEP import, and several bodies in one part

**Status: proposed (2026-12-24). Nothing here is built, and it has no milestone number.** Where it falls in the order is the maintainer's to decide, with the coordinator; *Where it could go* gives the choices. ROADMAP.md's stage 1 names both halves, *STEP import* and *Multi-body booleans*, and docs/roadmap/freecad-import.md waits on the first. The questions it raised were ruled on by Fable (2026-12-24), the maintainer's veto open; what he should see before a step starts is under *For the maintainer*. Its sources:

- **docs/ports/step-import.md,** the import's port note: how FreeCAD 1.1.3 reads STEP, its fixes by hash, and what OCCT's reader does with 75 files, renumbered ones, and hostile ones, measured on GitHub's runners.
- **docs/ports/bodies.md:** what a document may already do with several solids, run over MCP; what SolidWorks, Fusion, and FreeCAD do beyond it; which gaps matter; and what a bolted joint needs of bodies.
- **ARCHITECTURE.md,** which fixes the outline: "Imported geometry is an `import` feature that references a STEP file committed next to the document"; no B-rep in a document (invariant 6); a feature can target any body (invariant 7).
- **docs/study/bolted-joints.md** (#786), whose smallest useful joint is between two bodies of one part.

**Goal:** a person in the app and an agent over MCP work with more than one solid, and with solids somebody else drew:

- two plates in contact stay two, are drilled through together, and say what they press on;
- a vendor's STEP file becomes a body: put where it belongs, sketched on, filleted, cut from another;
- the file replaced by its next revision, each reference is found again by a rule the reply names, or fails loudly;
- the same document and the same file give the same bytes on every platform.

**Exit tests:**

- **Two plates over MCP,** a recorded session from its `spec.md`, as the bracket's is. A 60 × 40 × 15 block; a plate padded 10 on its top face with no `base`; two holes through both, ⌀9 above and ⌀6.8, 12 deep to a 118° point's shoulder, below, from one sketch, inside one transaction. By hand:
  - the bodies are 24000 − 405π = 22,727.654975 mm³ and 36000 − 2(138.72π + 11.56π·3.4/(3 tan 59°)) = 35,078.934827;
  - `interference` says they touch, on the block's top and the plate's bottom, over 2400 − 40.5π = 2,272.765498 mm²;
  - with a stand-in bolt, a ⌀8 shank 12 into the block under a ⌀13 head, it says the shank and the block overlap by 53.28π = 167.384057 mm³, and the head and the plate touch over 22π = 69.115038 mm²;
  - the plate thickened to 12 with the bolt left where it was, the head and the plate overlap by 44π = 138.230077 mm³.
- **A part somebody else drew, over MCP.** A 60 × 40 × 10 plate with two ⌀6 holes, in a STEP file, 24000 − 180π mm³, is imported, turned 90° about z and raised; a ⌀20 × 5 boss is sketched on its top face and joined: 24000 + 320π = 25,005.309649 mm³. The file is replaced by one with a hole moved clear of the boss: the volume is the same, the boss's sketch has found the top face again though its centroid moved, and a reference to the moved hole's edge is `reference_broken` with candidates.
- **Merges.** One branch replaces the file, another fillets an edge of the old one. `git merge` finds no conflict, and `silico check` fails the fillet by name. It never fillets another edge.
- **The oracle:** the volume, area, centre, bounds, and counts of every solid of AS1 (18), of FreeCAD's own test files, and of NIST's 33 match FreeCAD 1.1.3's import; and the 13 NIST files that state their own volume and meet it keep meeting it.
- **Hostile files:** every file in step-import.md's table fails with a structured error naming the feature, and none reaches past its own worker.
- **Determinism:** every read is in the stress reference, byte for byte on both checked platforms.
- **By hand:** the maintainer designs a bracket for a motor whose STEP file he downloaded, recorded in a walkthrough.
- **Review:** the council approves with `/adversarial-review --milestone`.

## The order

**Bodies first, then the import.** The first two steps change no document, wait for nothing, and are what a bolted joint and an assembly start from. `move` comes before the import's commands, because an imported part that can't be put anywhere is of little use.

**The import's risks before its format.** Its worker's step settles whether a file reads to the same bytes on both platforms, what a hostile one does, and how often a vendor's file is refused. Only then does the document gain a name tied to what the reader gives.

**The app last,** from an approved prototype, as every milestone since M5.

## Steps

Each step is one branch and one PR. **B** steps are bodies', **I** steps the import's. A step that adds a naming scheme takes the number that's next when it merges, and no two are in flight at once.

| Step | Needs | Builds | Done when |
|---|---|---|---|
| **B1** Today's bodies, held by tests | Nothing | **No new behaviour.** Two plates as a recorded MCP session, `crates/silico-cli/tests/two_plates.rs`, from its `spec.md`. **The server's instructions** and docs/mcp.md say how to drill through several bodies: one sketch, and a `hole` for each body with its own diameter and depth, inside a transaction, which saves both or neither; `undo` to the revision before takes both out | **By hand,** the exit test's two volumes, and: each hole's wall named `<hole>.hole.Face(G wall <sketch>.sketch.Vertex.<point>)`, stable, in both bodies at one point; that point moved, both walls' axes at its new place; the plate thickened, the bodies still 0 apart; the two joined, 57,806.589802 mm³; one ⌀9 hole through a union of undrilled ones, 60000 − 1012.5π = 56,819.137438 mm³, one body and one wall at each point; the 3MF with an object and the STEP with a product for each body. **Refused, in today's words:** a pocket that cuts its base in two, and a pad that misses it. **The sketch's face removed:** both holes fail, neither re-pointed. **The transaction:** the second hole refused and rolled back leaves the file as it was; `undo` with `to` takes both out |
| **B2** What touches, and what overlaps | B1 | **`interference`,** a read of the bodies, or of those named: for each pair, `apart` with the least distance, `touching` with each pair of faces and the area they share, or `overlapping` with the volume. It takes solids and where each stands, so an assembly's instances and a joint's screws can be given to it later. The published model, cancellable, taking a slot; never a warning in `check`. **Measured first:** what the area two faces share costs in OCCT, and whether it's right on curved faces, by a general fuse of the two solids against a common of each pair of faces | **By hand,** the exit test's four pairs, and: a ⌀10.2 pin in a ⌀10 hole through 20 mm, 20.2π = 63.460172 mm³; a ⌀10 pin through a ⌀10 hole in a 20 mm plate, touching over 200π = 628.318531 mm²; two boxes 0.01 apart; a box's edge on a face and a ball on one, touching over 0; a ball in a hollow, apart; a box inside another, its whole volume; two faces nearer than the fuzzy value the reply states, and just past it. **FreeCAD 1.1.3:** each volume by `common`, and each area by its faces' common |
| **B3** `move`, and `move` with `copy` | B1; its format seen by the maintainer | **First, its design,** `docs/design/`: the fields, the gate, each refusal as an example, its names, and what a pattern may copy across it. **The feature:** a `base`, a turn about an axis, then a shift, each number able to be an expression; its elements keep their names, as a draft's do. With `copy`, the base stays a body, and the copy's names are the pattern's whole-solid form under the move's own ID (`<id>.move.Face(S1 …)`), in the next naming scheme. The turn goes through the polar pattern's functions. Commands, MCP, `timeline`, and the reads take it as any feature | **By hand:** a 10 × 20 × 30 box from the origin, turned 30° about z, has its centre at (5 cos 30° − 10 sin 30°, 5 sin 30° + 10 cos 30°, 15) = (−0.669873, 11.160254, 15); turned 90° and then shifted 100 along x, at (90, 5, 15), which the other order wouldn't give; 6000 mm³ always. A fillet on a moved box's edge holds when the move changes. A copy's fillet, and the original's, each on its own edge. One body cut from two, by a copy. **A pocket from before a move, copied by a pattern after it,** as the design rules, never in the old place. **FreeCAD 1.1.3:** the same placements. **Determinism:** moves in the stress reference |
| **I1** The reader, in its worker | Nothing | **A read in `silico-step-worker`:** the file's bytes in, each solid's B-rep out, with its product's name and a count of what isn't a solid; a fresh process each time; healing on, every parameter set in code. **Checked before the transfer:** every real finite, no coordinate past a kilometre, the solids the occurrences come to, and no placement that scales or mirrors. **After it:** closed, valid, a volume above 0, within a kilometre, no tolerance past 1 mm. Caps on bytes, solids, and faces, measured and given by `version`. The core's typed request, and the fake kernel's. No document yet. **What a file with no angle unit does,** which a cone's half-angle would show; it's refused as one with no length unit is, if anything transferred reads an angle. **And a census** of 50 vendors' files, none of them committed: how many hold one solid, how many are invalid once healed, and why | **By hand:** a box in millimetres, inches, centimetres, and metres, 6000 mm³; three cubes; a pin, 1000π; a ball, 500π/3; a cube with 27 voids, 996,625; the plate, 24000 − 180π. **The files' own volumes,** NIST's 13. **Every row** of the note's *Hostile files* and *What it loses*, each with its error, the two that crashed OCCT among them; a named pipe that would hang a worker that opened it; environment variables that name other healing parameters, changing nothing. **Determinism:** every read, the four files that reach healing's address-keyed maps among them, in the stress reference on both platforms |
| **I2** The document and its names | I1, its bytes the same on both platforms; its format seen by the maintainer | **First, its design,** `docs/design/`: the fields as the note has them (`file`, `sha256`, `solid`), the names' spelling, the code for a file that changed, the digest of the reader's numbering in the fingerprint, and each error's words. **The `import` feature,** read, written, checked by the gate, and rebuilt; its names in the next naming scheme; its key the hash, the solid, and the STEP worker's identity. **One walk from a document's directory to a path it names,** its rules a workspace's, regular files alone opened. How far a path may lead is its parameter: an import's file is beside the document or below it, and an assembly's part goes where that plan says. The file read and hashed at every rebuild, off the UI thread, and watched | **A fillet on an imported edge** and a sketch on an imported face hold through a rebuild and an edit upstream. **The file** gone, another's bytes, its line endings changed by git, a Git LFS pointer, its name in another case, a link that leads out: each its own error, on the import, with what depends on it blocked, cached or not. **`solid` 1 changed to 2** breaks every reference and moves none. **The merge** of the exit test, by `git merge`. **Another reader's numbering** (a test's worker that gives the faces in another order) is drift that a save doesn't clear. **One read** serves three features, by the call record. The scheme's proof document |
| **I3** The file replaced | I2 | **`replace_import`:** every import of the file at once, or those listed, all or none, in one undo step; the old read from the cache or from a file given, the new one beside it; **each import's solid** the only one alike by volume, area, centroid, and counts, or the one the request gives; each stored name found by the note's two rules or left to break; the reply listing every name rewritten, by which rule, every one that wasn't, and every import of that file it left alone | **The plate with a hole moved:** 5 faces the same, the top and bottom as the only faces on their planes, the hole's wall not found. **The plate made longer:** 3, 4, and 1. **The same file renumbered:** every name, AS1's too, whose solids then come in another order. **A solid that nothing is alike to, or two are:** the whole call refused, nothing changed, the new file's solids listed by number, product, and measures, and the pairs it did find; the same call with the missing ones given goes through. **NIST pairs:** `ctc_01` ap203 and rd, all 139 faces and every edge; `ctc_05` ap203 and ap242, 152 of 156; `ftc_09` rd and ap242, 76 of 158 by the first rule. **Two faces that could both be it:** neither. A name inside a pattern's copy's name rewritten; no old file and no cache, nothing matched, and said |
| **I4** Commands and MCP | I2, B3 | **A command that imports a file:** a feature for each solid, named from its product, all in one undo step, and what was left out by kind. **Its tool and `replace_import`'s,** the instructions' line (`move` what's imported, sketch on its faces, replace the file by the command), and docs/mcp.md. **The done test,** a recorded session from its `spec.md` | **The exit test's second session.** Three cubes give three features, in the file's order. A file with two shells and no solid is refused, naming them. A file outside the document's directory, by a link or `..`, is refused |
| **I5** The oracle and the corpus | I2 | **Cases with a STEP file beside them,** built by Silico from the document and by FreeCAD 1.1.3 from the file, a fillet and a pocket on some. **`pixi run corpus`** reads its files through the `import`, and no longer through FreeCAD | **The exit test's oracle half.** The two NIST files whose own volume isn't met are recorded with their differences, and the triangles-only one (`nist_ftc_08_asme1_ap242-e1-tg`) is refused as invalid |
| **I6** The import in the prototype | I2's design | Fusion's way in and SolidWorks' behaviour, in docs/design/m5-ui/: choosing a file and what came of it, an import whose file is gone, *Replace File* with the list of what was found and what wasn't, Move/Copy, and the Hole dialog with several bodies chosen: whether its holes are one press of Undo, which the core would then group for every client | The maintainer's approval, recorded there |
| **I7** The import in the app | I3, I4, I6; in the GPUI app, the port's feature dialogs (docs/design/gpui-port.md) | The approved prototype, in whichever app ships then: the file copied beside the document, never over another; an untitled part saved first | **Through the app's own test platform:** the exit test's second session, by the UI alone, leaves the same text, but for its IDs |
| **B4** A body cut by a plane | B3; its type word seen by the maintainer | A `base`, a plane (an origin plane, a construction plane, or a planar face by name), and the side kept. A split is a copy, and each side cut | **By hand:** the 10 × 20 × 30 box at z = 12, 2400 and 3600; at 45° through an edge; a ⌀20 × 10 cylinder through its axis, 500π each side. The two halves come to the whole. A plane that misses, or lies on a face, is refused; the new face is named, and a sketch on it holds |
| **B5** Several tools in one boolean | B1; its format seen by the maintainer | `cut`, `fuse`, and `common` with a list of tools, a new form of each that leaves today's documents as they are, and each tool a source in the names | **By hand:** three pins cut from a plate, as three cuts give. FreeCAD's five fixes for compound tools (docs/ports/booleans.md), each a test |
| **W** The walkthrough | I7 | The maintainer's motor bracket, by hand | His run, recorded |

B2 follows B1, and I1 can run beside either. B4 and B5 hold nothing up.

## What a bolted joint takes from this

The maintainer asked for bolted joints native to Silico (2026-12-24). The joint is docs/study/bolted-joints.md's to design; this is what it can count on, and from which step.

| It needs | From | |
|---|---|---|
| Two bodies in contact that stay two | **Today;** held by B1 | A pad joins only the `base` it names |
| One hole through several bodies, each body's walls named, each its own size | **Today;** held by B1 | A hole for each body on one sketch, which does what SolidWorks' *Feature Scope* and *Hole Series* do between them |
| Which bodies a screw passes through, and how much of each | **Today** | Each wall's axis and ends, in `elements` |
| What's pressed together, over what area, and what runs into what | **B2** | A screw's thread in its own tapped hole overlaps on purpose: `interference` reports it, and whoever knows of the joint says why |
| Fasteners nobody modelled | **The joint itself** | By Fable's ruling they aren't bodies: a body is what a feature the user made leaves, and nothing may build on a screw. They're worked out from the joint and listed apart in every read and export. The joint's own study comes to the same. B2 takes any solid with its place, so a screw can be checked without being one |
| A plate that's a vendor's part | **I2, B3** | Its holes are faces with names like any other |

**So the smallest joint waits for no step here.** B1 is worth having first, since it's what turns "this works" into "this keeps working"; B2 gives the joint its contact area and its clashes.

## What earlier milestones leave

- **The STEP toolkits are linked already.** `silico-step-worker` is a process of its own with nothing in it but STEP's code, started for each export; the kernel's worker stays as it is.
- **A frame can carry a file.** The worker protocol's blobs share their bytes between copies; whether a hundred-megabyte file goes over well is I1's to measure.
- **Nothing in the core follows a path written in a document.** `file::Workspace` has the walk and its rules (links, case, what may be opened), for paths a client gives.
- **References already wait on a solid that's built.** A sketch on a face is placed in rounds (`face_plane`), and a fillet's edges are found in the base's map, so an imported solid's faces need nothing but names.
- **The whole-solid copy has its name form** (N10, `S1`), a polar pattern's angles their functions, and `Op::Translate` keeps an element map through a shift. A turn of one solid is new.
- **The tool list is at its ceiling.** What an agent is sent of the tools is held under 180,000 bytes, the most M7 may raise it to, and M7.5's tools bring it to 179,870 (#774; `TOOL_LIST_CEILING`). `add_feature` alone is about 52,000, which is why there's no command that takes a list of features. Every step here that adds a tool or a feature type (B2, B3, B4, B5, I2, I3, I4) either follows the trim planned for after M7.6 or raises the ceiling in a reviewed edit that says by how much.
- **The FreeCAD import's outline** brings each stored shape in "as the topology they are", through this `import`. This one brings solids alone, so what isn't one is left out there too, and reported, until that plan is detailed.
- **`corpus`** has FreeCAD read each STEP file and hands Silico the B-rep, which is why Silico's own reading was never tested.

## Where it could go

| | For | Against |
|---|---|---|
| (a) **B1, B2, and I1 now, beside M7;** the rest when M7's review is done | None of the three touches the document, so none crosses M7's work in it. They settle the import's largest unknowns early, and give the bolted joint and M8 what they share | Two milestones open at once, which M6 and M7 have been too. B2 adds a tool at a full ceiling and a command to the contract, and I1 adds to the stress reference: both need the maintainer before they merge |
| (b) All of it after M7, before the assembly | One thing at a time. An assembly of parts nobody can import holds only what was drawn in Silico | The joint and the assembly plan each wait, or build `interference` and the path walk themselves |
| (c) After the assembly | The assembly is the greater gap against the others | The FreeCAD import waits longest; vendors' parts are what most assemblies are made of |

**Recommended: (a).**

## Risks

| Risk | What would show it | Then |
|---|---|---|
| **An element's number belongs to the reader as much as to the file.** Healing splits edges, so an OCCT upgrade may renumber a file whose hash hasn't changed, and every name on it points somewhere else | The digest in the fingerprint (I2); the reads in the stress reference (I1) | Drift, cleared by `replace_import`'s matching alone. An OCCT upgrade then costs a match for each import, and may break references |
| **Vendors' files are refused too often.** Every file measured is NIST's or FreeCAD's | I1's census | An invalid solid accepted by a field that says so, the way back Fable left open |
| **A stranger's document runs OCCT's STEP parser** as soon as it's opened, over MCP too | It's how the feature works | A worker with no files and no network. Whether the feature may ship before that is the maintainer's |
| **Healing walks maps keyed by address** | The files that reach them, in the stress reference | Patched as OCCT's other such maps were, or the import waits |
| **A new exporter's file matches half its faces,** or none if the part was turned | `ftc_09`, `ftc_06`: measured | Said in the reply. References break and are picked again |

## For the maintainer

1. **Where this goes in the order** (above).
2. **A name with a hash's first digits in it** (I2). ARCHITECTURE.md says "Names stored in files are human-readable. No opaque hashes." Fable chose the digits because two branches can both make a count's next number, and the feature gives the hash in full. It needs his word, or the note's other form.
3. **`copy: true` uses a solid without consuming it** (B3), which amends D2, his decision of 2026-10-13. (The same design's D3 turned down a `move` for placing primitives, which have a `position`; this one is for solids that don't.)
4. **Whether the read worker must be shut in** before the feature ships (I1, I2).
5. **Repositories grow by every STEP file replaced.** "No LFS" was written of documents. The recommendation is to keep it, and to say in the import's reply how large the file is.
6. **Protected files:** I1, B3, and I5 add to the stress reference and the oracle's cases; B2, B3, B4, I2, I3, and I4 to the command contract, each with the tool list's bytes.

## Decided

Fable, 2026-12-24, on the maintainer's behalf, his veto open on each: the import's ten rulings are in docs/ports/step-import.md and the bodies' six in docs/ports/bodies.md, each under *Decided*, with what was turned down. On this plan:

- **The order above,** bodies first and the import's worker before its document.
- **A design comes to the maintainer before any step that adds to the format,** `move`'s before B3, the import's before I2, and B4's and B5's before each.
- **`move`'s copied names are ruled on before they're built.**
- **No command that takes a list of features.** Options: a command and its tool, its features' schema left to `add_feature`'s; a command with no tool; `add_feature` taking a list; none. Two holes in one transaction are saved together or not at all, and the import's own commands each make one undo step. A list can be added later without changing anything.
- **`replace_import` takes every import of a file at once,** and never pairs solids by the best match: alike, or given.
- **If the two platforms had read a file differently,** the import would have stopped after I1, its numbers unfit for names, with healing kept and OCCT patched; the bodies' steps would have gone on.
