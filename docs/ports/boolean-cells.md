# Boolean cells: which copy of a copies step cuts or adds

What this closes: `instances_changed_nothing` and `holes_changed_nothing` judge each input of a copies step (`Op::Copies`: a pattern's copy, a hole's hole) by the history's fates alone, its faces in the result (docs/design/m6.0-patterns.md, section 4.3; docs/ports/patterns.md, decision 6). So a copy that cuts or adds is named all the same when none of its own new faces is left in the result. Through holes ⌀2 in a 3 × 3 grid 1.2 apart, the centre hole's wall lies wholly inside its four neighbours: instance 1,1 is named, though it alone removes its core, 0.1728 mm² in section and 1.728 mm³ through the 10 mm plate (decision 6, *What the warning can wrongly name*; pinned until now by silico-kernel's `an_inner_hole_whose_walls_lie_in_its_neighbours_is_named_though_it_alone_cuts_its_core`). Fable's fix (2026-12-03): read the cells OCCT's boolean already splits its inputs into, and which inputs hold each. This note is that fix's port: what OCCT 7.9.3 computes, how the kernel reads it, the rule, its edge cases, and what it changes.

FreeCAD has nothing to port here. It builds a copy that changes nothing silently (patterns.md, decision 6), and has no warning to make exact. The reference is OCCT's own boolean, which decides the result from exactly these cells.

## What OCCT 7.9.3 computes

Read in OCCT 7.9.3's source, as Silico builds it (`third_party/occt/`, `V7_9_3`; none of Silico's six patches touches what follows):

1. **The builder.** `BRepAlgoAPI_BooleanOperation::Build` makes a `BOPAlgo_BOP` for a fuse or a cut (`BRepAlgoAPI_BooleanOperation.cxx`), held as the algorithm's builder and returned by `BRepAlgoAPI_BuilderAlgo::Builder()` (`BRepAlgoAPI_BuilderAlgo.hxx`, a `BOPAlgo_PBuilder`, a pointer to `BOPAlgo_Builder`). Its `Images()`, `Origins()`, and `ShapesSD()` are public (`BOPAlgo_Builder.hxx`, "Images/Origins").
2. **Every argument's solids are split, before the result is built.** `BOPAlgo_BOP::PerformInternal1` fills the images of vertices, edges, wires, faces, shells, and then solids (`FillImagesSolids`, step 3.6), and only then builds the result (`BuildShape`, step 4).
3. **Each solid is split by every face inside it, whoever's.** `BOPAlgo_Builder::FillIn3DParts` (`BOPAlgo_Builder_3.cxx`) classifies every split face of every argument against a draft of every argument's solid (`BOPAlgo_Tools::ClassifyFaces`), and keeps, for each solid, the faces inside it. `BuildSplitSolids` splits each solid that has any by them (`BOPAlgo_BuilderSolid`). So the pieces of each argument are the pieces of the whole arrangement of every argument's faces that lie in that argument.
4. **A piece two arguments share is one shape.** `BuildSplitSolids` then keys each piece by the set of its faces (`BOPTools_Set`, compared by `IsSame`, orientation ignored): the first piece with a set is kept, `Images()` of every argument lists that kept piece, `Origins()` of it lists every argument whose piece it is, and `ShapesSD()` maps each duplicate to it. Faces two arguments share were already made one shape by the face step (`FillSameDomainFaces`), so a piece of the base inside a copy, and the copy's piece there, have one set of faces and are one shape.
5. **A solid that meets nothing has no image.** A solid with no face inside it and no split shell isn't split (`FillIn3DParts`, "no need to split the solid") and `Images()` has no entry for it. Its own faces are seeded among the sets first (`BuildSplitSolids`, step 0), so another argument's piece bounded by the same faces is that solid itself: a copy wholly inside the base, meeting none of its faces, leaves the base split into the rest and a piece that is the copy.
6. **The result is these pieces.** `BOPAlgo_BOP::BuildRC`: a cut keeps each piece of the base that no tool's pieces hold (`aMArgsIm` against `aMToolsIm`, by the shared shapes of 4); a fuse takes every piece, and `BuildSolid` makes the result's solids from the faces bounding them. So OCCT decides what a cut removes and a fuse adds by exactly these cells: a piece of the base goes when some copy holds it.

`Origins()` would give each piece's holders at once, but leaves out a solid of 5 as its own holder (a solid that wasn't split isn't recorded as its own origin), so the kernel reads `Images()` for each input instead, a solid with none its own cell. `ShapesSD()` adds nothing for solids that `Images()` doesn't already share.

The images are there however the boolean then builds its result. A boolean of open solids builds it another way (`CheckArgsForOpenSolid`, then `BuildBOP` from the faces), after the solids' images are filled; Silico's copies are of valid closed solids, and the kernel checks the result's validity as before.

## How the kernel reads them

In the bridge's `copies_boolean`, after the boolean and its history: for each input in the request's order (0 the base, then the tool where the hole's own cut gives it, then each copy), each of its solids (`TopExp::MapShapes(input, SOLID)`, so a copy of several solids, given to OCCT as that many tools, is one input still), its pieces (`Images()` of it, or the solid itself), each numbered by an indexed map on `IsSame`, as (cell, input) pairs. The kernel's Rust groups them by cell, and gives each cell as the sorted list of inputs holding it, each list once, the lists sorted (`History::cells`). Neither OCCT's order nor how many cells share a set of holders shows, so the cells are the same on every run and platform whenever the split is, and what the rule reads is all that's kept.

Workers stay dumb (ARCHITECTURE, invariant 2): the kernel reports which inputs hold each piece, raw, and the core decides what that means.

## The rule

An input k ≥ 1 of a copies step:

- **of a cut removes something** when some cell holds the base (input 0) and k is the first input after the base to hold it: that cell is the base's, it goes, and k alone of the inputs before it takes it;
- **of a fuse adds something** when some cell doesn't hold the base and k is the first input to hold it.

This is section 4.3's "earlier" exactly: of copies that land on each other, the first cuts or adds and the later ones change nothing; and the centre hole of the grid holds its core, a cell of the base no earlier hole holds, so it removes something.

**The warning names an input when the cells and the faces both say it changed nothing.** The faces' rule (section 4.3, unchanged) still says how: missed, none of its faces in the result, or landed, each of them in the result also an earlier input's. In exact geometry the cells' "nothing" implies the faces': a face of input k in the result, not an earlier input's, bounds on its inner side a piece inside k and inside the base that goes (a cut), so if an earlier input held that piece, the face would lie inside that input, and go too, or on its boundary, and be that input's face as well (point 4); either way it isn't such a face, so k is the first to hold a piece of the base. So taking both only matters where OCCT's classification, under its fuzzy value, is less than exact, and there it names less: a warning lost, never a copy that cuts named as idle, and never a message that says what isn't so (a copy named "landed" has each of its faces in the result an earlier input's, as the faces said).

An input the cells show changing something is never named, whatever its faces. An empty list of cells (a history no copies boolean made: the fake's own steps, hand-made histories in tests) leaves the faces' rule alone, as before.

## Edge cases

- **Same-domain faces.** Two inputs' coincident faces are one split face (point 4), so a copy that lands exactly on another shares every cell with it, and the later one changes nothing; a pocket flush with the base's side splits the base by its inner faces only, the coincident side face one face of both. Probed below.
- **The fuzzy value.** Every boolean runs with FreeCAD 1.1.3's automatic fuzzy value (docs/ports/booleans.md). What lies within it is merged before the split, so two copies closer than it are one cell, the later changing nothing; what's built is that one cell too, so the verdict says what was built. Probed below.
- **A copy touching the base only on a face.** No face of either is inside the other: a cut's copy holds no piece of the base and changes nothing (missed, as before); a fuse's holds a cell of its own and adds it (a solid meeting the base on a face fuses into one). Probed below.
- **A copy wholly inside the base, meeting none of its faces** (point 5): the base's inner piece is the copy itself, held by both: a cut removes it (a void, one solid with an inner shell, which the hole builds as FreeCAD does), a fuse adds nothing.
- **A base of several solids**, or a copy of several: each solid's pieces, all held by its input.
- **A base cut in pieces, or copies off the base**: refused before the warning, as before (decision 6); the cells change neither refusal.

## What it changes

- **The protocol** (`silico-protocol`): `History` gains `cells: Vec<Vec<u32>>`, each cell's holders, and `History::validate` checks it: each list non-empty, sorted without repeats, every input within the operation's; the lists sorted without repeats. Every other operation's is empty. The copies request is unchanged.
- **The kernel**: `copies_boolean` reads the cells (above). No other operation changes; the boolean, its result, and its fates are untouched, so every shape, name, and fingerprint is as it was.
- **The core**: `pattern::nothing_changed` takes the step's operation (a hole's own cut is a cut) and names an input only where the cells agree.
- **The fake kernel**: its copies keep every copy whole, so each holds a cell of its own (a cut's beside the base, a fuse's apart), and its verdicts are as before.
- **The rebuild cache**: its entries hold the history, so its format is `silico cache 11`; entries of 10 are misses, rebuilt once.
- **Protected files.** `tests/determinism/oracle-reference.json`: its existing digests stay (its `history` digest is the fates, counts, and ends as before M2.7, and no B-rep changes), but the determinism test names every `History` field, so the cells have a key, `cells`, for each case whose history has them: the 55 pattern and hole cases, each gaining that one line, no other line changed (re-recorded on Fable's word for the maintainer, 2026-12-12). The stress references aren't touched (`stress.cpp` makes no copies). No golden or contract file changes: the geometry is the same. The contract's gloss of `changed_nothing` (`pattern.json`, `tools.json`: "its copy adds or removes nothing: none of its faces is in the result") stays as it is: what it says of the faces is now needed for the state but no longer enough, a known gap in the gloss, left for the contract's next change.
- **Verdicts.** Only ever fewer names: every name the cells take away is a copy that cuts or adds. Two changed, each by hand: the grid's centre hole (above), and a hole drilled first at the centre of six others that cover its disc (silico-kernel's `a_hole_inside_the_others_union_is_or_isnt_warned_of`): the faces named it, as the six took every face of it; by section 4.3's order the earlier inputs are the base and the holes before it, so the centre, first, cuts its 90π, and each of the six its crescent outside it, and nothing is named (Fable, 2026-12-12). The removed volume, the seven's union, is 6 (r² φ + r R sin φ) × 10 = 739.884 mm³ (r = 3, R = 2, φ the half-angle of each outer arc).

## Probes

On the real kernel (OCCT 7.9.3, the VM), each case's cells as the kernel reports them:

On the plate of the hole tests (40 × 40 × 10, its top z = 0), on the VM (Linux x86, OCCT 7.9.3 with Silico's patches), each copy by `Op::Copies` on the real kernel worker. "Faces" is how many of each input's faces are in the result (kept or modified), the faces' rule's measure.

| Case | Volume change | Cells (holders) | Faces by input | Cells' verdict |
|---|---|---|---|---|
| The grid: ⌀2 through holes 1.2 apart, 3 × 3, the base holed at 0,0, the 8 copies inputs 1–8 (0,1 0,2 1,0 1,1 1,2 2,0 2,1 2,2) | −147.480 (the nine's union 178.896 less the seed's 10π) | 70 sets, among them `[0, 4]`: the centre's core, held by the base and 1,1 alone | `[7, 1, 1, 1, 0, 1, 1, 1, 1]`: 1,1 none | every copy cuts; 1,1 by its core |
| The same, the nine in one hole's own cut (the tool first, `with_tool`) | −178.896 | `[0, 5]` the centre's (input 5, 1,1) | `[6, 1, 1, 1, 1, 0, 1, 1, 1, 1]` | every hole cuts |
| The fuse's mirror: ⌀2 bosses 3 tall on the plate, 3 × 3 at 1.2 | +44.244 | the centre's `[4]` | `[8, 2, 2, 2, 1, 2, 2, 2, 2]`: the centre's cap only | every copy adds |
| Two 4 mm pocket copies exactly on each other (landed) | −32 | `[[0], [0, 1, 2], [1, 2]]` | `[6, 5, 5]` | the first cuts, the second nothing (landed) |
| A 4 mm cube resting on the top, and a copy, cut | 0 | `[[0], [1], [2]]` | `[6, 1, 1]`: each bottom, the top's piece too | nothing (landed on the top) |
| The same, fused | +128 | `[[0], [1], [2]]` | `[6, 5, 5]` | each adds |
| A pocket flush with the plate's side, and a copy | −64 | `[[0], [0, 1], [0, 2], [1], [2]]` | `[6, 4, 4]` | each cuts |
| A 2 mm cube inside the plate meeting no face, and a copy, cut | −16 (two voids) | `[[0], [0, 1], [0, 2]]` | `[6, 6, 6]` | each cuts |
| The same, fused | 0 | `[[0], [0, 1], [0, 2]]` | `[6, 0, 0]` | nothing (missed) |
| A cube above the plate, and a copy, cut | 0 | `[[0], [1], [2]]` | `[6, 0, 0]` | nothing (missed) |
| A 4 mm pocket (the tool, `with_tool`) and copies at x 5, 5.00001, and 5.001: the second within the fuzzy value of the first (about 5.7e-5 here), the third outside it | −64.008 (two pockets and the third's 0.001 × 4 × 2 sliver) | `[[0], [0, 1], [0, 2, 3], [0, 2, 3, 4], [0, 4], [1], [2, 3], [2, 3, 4], [4]]` | `[6, 5, 4, 4, 4]` | the 5.00001 copy nothing (merged into the 5's cells), the 5.001 copy cuts its sliver |
| A pocket and a copy half over it | −48 | `[[0], [0, 1], [0, 1, 2], [0, 2], [1], [1, 2], [2]]` | `[6, 4, 4]` | each cuts |

So the cells take the grid's centre off the warning, and agree with the faces' rule in every other case here. Over silico-kernel's and silico-core's suites, two verdicts change, both names taken away (above, *Verdicts*).

## Tests

- silico-kernel: the grid's centre hole no longer named, its volume the nine holes' union as before (the pinned test's expectation flipped, as the behaviour is now right); the probes above as tests, each volume by hand; the fuse's mirror, a 3 × 3 grid of bosses 1.2 apart, its centre boss adding its core.
- silico-core: `changes_by_cells` and `nothing_changed` on hand-made histories, a cut's and a fuse's, landed copies, the base alone, and no cells.
- silico-protocol: `History::validate` refusing each malformed list of cells; the frames' round trip carrying cells.
- Every existing changed-nothing test keeps its verdict unless the old one was wrong.
