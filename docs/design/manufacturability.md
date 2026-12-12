# Design: manufacturability (the shop, its checks, and each body's machine)

**Status: draft, for the maintainer (2026-12-12).** It answers Trevin's idea of 2026-11-27, written down as:

- the user lists the manufacturing processes and machines they have access to, each with its limits (bed size, work volume, and so on);
- Silico flags designs that can't be made on any of them;
- the agent labels which machine each part is made on.

The reason is Silico's purpose: an agent-native CAD should end in parts the user can actually make on their own equipment.

Nothing here is built. This document gives the decisions (section 2), each with its options and a recommendation, and then the design as recommended (sections 3 to 9): the file, the checks, the commands, MCP, the app, and the steps. Its sources are marked as follows:

- *M4.1 §N* and *decision N*: docs/design/m4.1-command-api.md. *M4.9*: docs/design/m4.9-mcp.md. *M5.0 §N*: docs/design/m5.0-app.md. *M6.0 §N*: docs/design/m6.0-patterns.md. *D N*: docs/design/m2.1-document-format.md. *M3.2's D5*: docs/design/m3.2-sketch-format.md.
- *solidworks.md* and *fusion.md*: docs/ux/, whose *Manufacturability* and *Machines and manufacture* sections this PR adds from SolidWorks' DFMXpress, Costing, and Print3D help and Fusion's Machine Library, Manufacture, and Inspect help.
- *FreeCAD*: the reference clone at `~/Git/FreeCAD`, main at `876271d660`. FreeCAD 1.1.3, Silico's reference, has no manufacturability checks outside CAM. Its main branch has since gained a CAM machine model (`src/Mod/CAM/Machine/models/machine.py`, `cdd9d685fe`, 2026-03-09, not in 1.1.3): one JSON file a machine (`.fcm`), kept in the user's asset directory (`Path.Preferences.getAssetPath() / "Machines"`), each linear axis with a `min_limit` and a `max_limit`, and a toolhead of type rotary, laser, waterjet, plasma, or wire EDM. It's cited where it bears on a decision; there's nothing to port.

It describes shapes and changes none. No schema, contract, or command changes with this PR. Section 10 lists the protected files the steps would change, for the maintainer, as M6.0 §11 does.

## Already decided

Cited, not reopened:

- **ARCHITECTURE.md's invariants.** The command API is the one way in, and every client is equal (3). Workers return raw facts, and the core decides every judgment (2). Documents are git-native text (6). Results are deterministic (5). Errors are structured, naming the elements at fault (9).
- **A server's workspace** (M4.1 decision 26; M4.9): `silico serve` refuses any path outside its workspace or through a link out of it, and walks a path without looking a name up in a directory outside the workspace, so no lookup outside it can wait on a slow mount. Reads are held to it as writes are (`file::Workspace`). The shop's lookup keeps this rule (decision 1.1).
- **Check's warnings never fail anything** (M4.1 §2, *Warnings*; decision 17). A warning has an error's shape and a code from `warning-codes.txt`, protected.
- **The tight box.** Every built feature's fingerprint holds its solid's tight bounding box (`bbox`, `[Length; 6]`, to the nanometre), OCCT's `BRepBndLib::AddOptimal` without triangulation or tolerances, as FreeCAD's `Shape.optimalBoundingBox(False, False)` (ARCHITECTURE.md, *Fingerprints*). `mass_properties` doesn't return it. The app's document measures say so in a `SEAM` (`crates/silico-app/src/model_measures.rs`): "A box in `mass_properties`' answer would free it, a change of its contract (the maintainer's)". That's #602's open contract item, taken up here as MK.1.
- **Every built feature's solid is described once a rebuild** (M4.4, docs/design/m4.4-describe.md), cached with its step: each plane's outward normal and a point on it, each cylinder's, cone's, sphere's, or torus's axis and radii, each edge's curve and ends. It's kept on the model, so a read asks no worker. M6.3 added each face's orientation (`FaceOrientation`), a raw fact the core reads a face's outside from.
- **A body** is the solid at the end of a chain of `base` links that nothing consumes. `timeline` lists the bodies by their last feature (M5.0 §7). A body has no object of its own until multi-body work.
- **What an edit reaches** (M4.1 decision 28): an edit of `name` or `note` reaches no feature, so its commit writes no fingerprint.
- **Behavior follows SolidWorks, and visuals and UI follow Fusion** (CLAUDE.md). Where both are silent, FreeCAD, then the recommended option.
- **App UI is designed as an HTML prototype the maintainer approves before it's ported** (the maintainer's rule, 2026-11).
- **Exactness over heuristics** (the maintainer's rule). Silico does exactly what the input says. It never snaps or guesses, and it says when it can't judge.

## 1. Scope

**In:** a list of the user's machines, each with the limits of its process. A check of each body against each machine, by rules exact on Silico's geometry, each flag naming the elements at fault. A body's machine and orientation, recorded in the document. Commands and MCP tools for all of it. The app's machine dialog and a body's *Make* section, outlined for the prototype.

**The first processes:**

- FDM printing;
- resin printing (SLA, DLP, MSLA);
- 3-axis milling;
- laser cutting;
- waterjet cutting.

**Out:**

- CAM: toolpaths, feeds, G-code (ARCHITECTURE.md's stage 3);
- slicing, and supports as geometry;
- costing and time estimates;
- materials (Silico's documents have none yet);
- nesting several parts on a sheet or a bed;
- assemblies.

Section 9 lists what comes later.

## 2. Decisions

Each decision lists its options and recommends one. Sections 3 to 9 are written as the recommendations have it.

### Decision 1. Where the machine list lives

Options:

- **(a) Per user, outside the repository.** For example `~/.config/silico/machines/`, as FreeCAD main's CAM keeps a `.fcm` per machine in the user's asset directory, and as Fusion's *My Machines > Local* keeps "machine definitions saved locally on your computer" (fusion.md, *Machines and manufacture*). The user lists their machines once, and every project sees them. But a check's result then depends on a file no commit holds. CI and a collaborator's clone see no machines, so `silico check` warns differently on each, and git shows nothing when a machine changes. A server would also have to read outside its workspace.
- **(b) Per project: a file in the repository, beside the documents.** It's committed, diffed, and reviewed like the parts it judges. A check's result is a function of committed text alone, so CI, a collaborator, and every client get the same warnings. Sharing it is committing it. An agent reads and writes it through commands, as it does a document. The cost: a user with one shop and many repositories copies the file into each.
- **(c) Both.** A per-user library to choose machines from, and the project's file, the only one checks read, which holds copies. This is Fusion's model. Its *Document* folder holds "machine definitions used in the current Fusion design file", and editing one there affects "only this instance of the machine definition". SolidWorks Costing's templates are likewise outside the part, while "Costing information for a specific part is contained in the SOLIDWORKS part file" (solidworks.md, *Manufacturability*).

**Recommended: (b) now, with (c)'s user library as a later addition.** (b) keeps every result a function of the repository's text (invariants 5 and 6). The library changes nothing in the file or the checks: it's a list to copy from (section 9).

**Sub-decision 1.1: finding the file.**

Options:

- (i) One fixed name, found in the nearest ancestor of the document's directory, stopping at the repository's root (the nearest directory holding `.git`), as `.editorconfig` and `rustfmt.toml` are found. In a server, the walk also stops at the workspace's root, whichever comes first, and goes through `file::Workspace` (decision 26), so it never looks a name up outside the workspace, and a shop that's a link out of it is refused.
- (ii) Only at the repository's root.
- (iii) Named by a path in the document's header (a format change, and a path that breaks when either file moves).

**Recommended: (i)**, the name `silico-shop.json`. One shop at the repository's root serves every document in it, and a subdirectory can have its own. In a server, the workspace's root bounds the walk as a `.git` does, so a document below it finds a shop at the workspace's root. Elsewhere, where no `.git` is found above the document, only the document's own directory is looked in, so a stray shop in a home directory or `/tmp` never applies to every loose part below it.

What a client finds then depends on one thing beyond the document: a server started on a workspace narrower than the repository doesn't see a shop above it. That's decision 26 as built, and it isn't reopened here. Every answer names the shop it read (`path`, `digest`, or `null`), so the difference is visible, never silent. docs/mcp.md says to give `--workspace` the repository's root where the shop is shared.

### Decision 2. The machine model, and what's checkable

**2.1 Orientations.** A part is judged in an orientation, which says which way is up on the machine.

Options:

- **(a) The 24 square orientations.** The machine's +Z is one of the body's six axis directions, and its +X one of the four perpendicular to it, as Fusion's setup orientation "Select Z axis/plane & X axis" picks them (fusion.md). This is exact from today's geometry, since every rule below reads normals and boxes along the body's axes.
- **(b) Any rotation.** A long bar fits a small bed on its diagonal. Fitting it needs the body's minimal box in any rotation: a new kernel read (OCCT's `BRepBndLib::AddOBB`, or a hull), with its own determinism check.

**Recommended: (a) now.** A part that fits only at a slant is judged as not fitting. The message says so ("in none of the 24 square orientations"), so the result is exact about what it claims. (b) comes later and is additive (section 9). SolidWorks Print3D's *Orient to Fit* turns the model only "about its axis normal to the print bed".

**2.2 The processes, their limits, and what each check costs.** For each process, the machine's fields are its limits. A field is in the schema only once a step checks it, so the file never holds a limit Silico silently ignores. M6.0 decided the same of grammar no feature makes: it's "surface no test can reach".

| Process (`process`) | Limits (fields) | Check | Exact from today's geometry? | Needs | Cost |
|---|---|---|---|---|---|
| FDM (`fdm`), resin (`sla`) | `build_volume` [x, y, z] | The body's box fits in an orientation | **Yes**: the fingerprint's tight box, in nanometres, an integer comparison | `mass_properties` returning the box (MK.1, a contract change) | Low |
| | `max_overhang` (an angle from vertical), `supports` | Each face facing down past `max_overhang`, not on the bed, is an overhang | **Planes: yes** (the normal). **Cylinders and cones whose axis is vertical: yes**, once `describe` gives each analytic surface's frame, whose handedness with the face's orientation says which way its normal points. **Other curved faces: no** | Each analytic surface's frame in `describe` (MK.3, small). Then MK.4's face facts | Low, then medium |
| | `min_wall` | The thinnest wall | **No** | A wall-thickness read: the least distance between two faces whose closest points face each other through material (`BRepExtrema` on pairs pruned by box), or rays from sampled points | High. Later (section 9) |
| | (resin) drain | A void with no way out traps resin | **No**, and no feature makes a closed void today (shell's hollow body waits) | A count of each solid's shells | Low, once hollow bodies exist. Later |
| 3-axis mill (`mill_3axis`) | `travel` [x, y, z] | The box fits the travel | **Yes**, as the build volume | MK.1 | Low |
| | `sides` (`top`, or `top_and_bottom`) | Undercut: a face facing away from every side the machine cuts from | **Planes: yes.** Cylinders and cones whose axis is parallel to a side's direction: yes, with MK.3's frames. **Other curved faces: no** | MK.3, then MK.4's face facts | Low, then medium |
| | | Shadowed: a face facing a side, but behind material | **No** | A visibility read (rays along the side's direction), as Fusion's *Accessibility Analysis* highlights "undercuts and regions that may be inaccessible" | High. Later |
| | `tools` [{`diameter`, `reach`, `end`}] | Inside radius: a concave cylinder parallel to a side's direction, of radius under the smallest tool's | **Yes**, with MK.3's frames (concave when the outward normal points to the axis) | MK.3 | Low |
| | | Sharp inside corner: a concave straight edge parallel to a side's direction | **No**: `describe` gives no edge's faces | Each edge's two faces and their outward normals at its middle (MK.4) | Medium |
| | | Reach: a concave cylinder deeper below the top than any tool small enough to cut it reaches | **No**: needs each face's extent along the side | Each face's tight box (MK.4) | Low |
| Laser (`laser`), waterjet (`waterjet`) | `thicknesses` [..] | Flat: every face is perpendicular to the sheet's normal or lies in its top or bottom plane, and the thickness between those two planes is one of the stocked sheets | **Yes**, for every face today's sketch features make. A cylinder whose axis is the normal is a straight cut side. A cone, a sphere, a torus, or a cylinder at an angle to the normal always has normals off the sheet's plane, so it's exactly not flat (a taper or a curve no 2D cut makes). Extrusions and B-splines aren't judged (`not_checked`) | Nothing new | Low |
| | `bed` [x, y] | The flat part's box fits the bed | **Yes** | MK.1 | Low |
| Sheet metal | (later) | Bends, radii, flat pattern | **No** | A sheet-metal feature first | Later |

**MK.4's face facts** are a kernel request of their own, asked only for a body's last solid and only when a shop is found, never in `describe` (which runs for every built feature, shop or none). They're raw, as `describe`'s are:

- each face's parameter box (`BRepTools::UVBounds`) and its tight box;
- each edge's two faces, the direction of its curve on each face's parameter plane where that curve is a line there, and each face's outward normal at the edge's middle.

The core computes the rest in Rust (`libm` for its trigonometry):

- the extremes of a face's outward normal, analytically, from its surface's frame and its parameter box, only where the box is exactly the normals the face has:
  - a plane, a cylinder, or a cone, whose normal depends on one parameter alone, so any face of it takes every value its box's range of that parameter gives;
  - a sphere or a torus whose face is the whole box: one outer wire, no inner wires, its edges along the box's four sides (true of a revolve's or groove's face of an arc, and of a fillet's face between two lines, before anything cuts into it).

  Any other face, a sphere notched by a pocket among them, is `not_checked`, never estimated;
- an edge's concavity, from the two normals and the edge's direction.

The request runs on the read's own kernel client at the model's generation, as `distance`'s does (`command::measure`). Its answer is kept on the model, a body's at a time, as element maps are, and cached under the step's key. A crash, a hang, or a refusal makes the rules that needed it `not_checked` for that body, the fault named in their cause: it never fails `check`, whose warnings never fail anything, nor `manufacturability`.

**Recommended:** the fields above, five process words, and the steps in section 8. The checks marked *Yes* come first (MK.3), MK.4's face facts next, and the rest later. Two more choices are part of this recommendation:

- **The units are the document's.** Lengths are `Length` and angles `Angle`, exact, so a 3 mm sheet matches a 3 mm part exactly, never within a guess.
- **Tolerances are OCCT's,** used by FreeCAD too. Angles are compared to `Precision::Angular()` (1e-12 rad), so a 45° chamfer under a 45° limit passes, and a vertical wall faces neither up nor down. Distances along a direction are compared to `Precision::Confusion()` (1e-7 mm).

### Decision 3. What gets flagged, and how

Options:

- **(a) Every flag a `check` warning.** One call, as agents and CI already run. But a body is judged against each machine in up to 24 orientations. Every overhang and undercut face as a warning would bury the document's own warnings under the 100 listed (M4.1 §6, *Limits*).
- **(b) A read of its own, `manufacturability`, with every flag, and `check` warning only of the verdicts that mean a part can't be made as recorded.** Those are: a body no machine in the shop can make; a body whose recorded machine can't make it in its recorded orientation; a recorded machine the shop doesn't have; a record on a feature that doesn't start a body; and a shop that can't be read. This is DFMXpress's split. Its pane lists "Rules Failed and Rules Passed", and a failed rule's instance "highlights the problem area in the model", apart from rebuild errors (solidworks.md, *Manufacturability*).
- **(c) The read alone, nothing in `check`.**

**Recommended: (b).** `check` stays the one call that says whether anything is wrong, without growing by the size of a shop. The read gives the detail on demand. (c) leaves CI blind to an unmakeable part.

`check`'s answer then depends on the shop's bytes as well as the model, so it names the shop it read (`shop`: its `path` and `digest`), as `model` names the revision. So does the CLI's `check --json` line.

`timeline` doesn't read the shop. Its marks stay the model's alone: each entry's `warnings` count (M5.0 §7) counts the model's warnings, and the five shop warnings are worked out in a pass of their own in `check`, outside `warnings::per_feature`. The app marks them two ways: the browser's machine label in the error tone, from `manufacturability`, and What's Wrong, from `check`'s warnings as it reads the rest, listing them under a group of their own, *Making*, each row selecting its body (section 7). M5.0 §7's definition of the count is amended to say so (section 10).

Each flag has an error's shape:

- `code`, from a new list, `make-codes.txt`;
- the `feature`, the body's last feature, whose solid was judged;
- the `elements` at fault, by stable name where they have one, the first `limit` (at most 100) and the total;
- the `parameter`, the machine's limit, `machines.<id>.<field>`, by ID as M4.1's decision 15 names a sketch's members;
- the `cause`, with the numbers;
- a `suggestion`.

Flags never fail anything. A flag is either a **limit** (the machine can't make it) or **advice** (it can, with something extra: supports). Only limits decide a verdict. A rule that can't judge an element says `not_checked`, naming it, and the verdict is then `not_checked`, never `makeable`.

### Decision 4. How a body's machine is recorded

**4.1 Where.**

Options:

- **(a) In the document, as a field on the feature that starts the body** (the first feature of its chain): `"make": {"machine": ..., "up": ..., "x": ..., "confirmed": ...}`. The chain's first feature stays the same as features are appended. Its last feature changes with every fillet, so a record keyed to it would move. `set_field` and `add_feature` write it as they write `note` (M4.1 §5: `note` set to `null` removes it), so no new edit command is needed. It's a format change, approved by the maintainer as M6's were.
- **(b) In the document, a top-level `make` list** keyed by each body's first feature. The same data, but a removal or a timeline edit must rewrite its keys as `base` links are rewired (M5.0 §7), and `rewired` would have to report a change outside any feature.
- **(c) Outside the document**: in the shop file (by document path and body), or in a sidecar beside each document. The shop would change with every part, and a document's paths break when it moves. A sidecar splits one part's record across two files.

**Recommended: (a).** The record is a fact about the part, like a material, so it lives and diffs with the part. SolidWorks Costing keeps its information in the part file, and Fusion keeps each setup in the design. When bodies get objects of their own (multi-body work), the field moves to the body, by a format change then.

**Where a record stands is never a refusal.** The gate checks `make`'s shape alone. A record left where no body starts is `check`'s warning `make_not_a_body`, naming the body's first feature in its suggestion. That happens when:

- `move_feature` or a `set_field` of `base` gave its feature a base;
- a suppression or a boolean took its body;
- it was written on a sketch.

So no timeline edit, and no git merge of two edits each the gate takes, is refused over a record. A record never moves by itself: removing a body's first feature removes its record with it, and a move leaves it where it was, warned of. Either way the body is shown unrecorded, loudly, in the read and the outline.

`make` joins `name` and `note` among the fields whose edit reaches no feature (decision 28, amended by MK.5). It changes no fingerprint, no cache key, and no rebuild.

**4.2 The orientation is recorded with the machine** (`up` and `x`, decision 2.1), because a verdict holds only in an orientation. A printed part's overhangs and a milled part's sides depend on which way is up.

**4.3 How the agent proposes, and how the user confirms.**

Options:

- **(i) A `confirmed` field.** The agent writes `make` with `"confirmed": false`, a proposal. The user confirms in the app (*Confirm*, which sets it `true`), or tells the agent, which then sets it. The read and the app show a record as proposed or confirmed, and git shows each change of it.
- **(ii) No field.** Every write is the label, and the user's review is the diff and the app's mark on features another program changed (M5's outside tone).
- **(iii) Proposals only in the read.** The core proposes, and only the user writes `make`.

**Recommended: (i).** Trevin's idea has the agent label the part. (iii) takes that away. (ii) leaves a proposal and a decision looking alike in the file.

`check` judges a proposed record exactly as a confirmed one: being unconfirmed is no warning in itself, and a proposal to a machine that can't make the part warns `machine_cannot_make` all the same. So writing a proposal never quiets `check`.

The API can set `confirmed` like any field: every client is equal (invariant 3). The MCP instructions ask the agent to set it only on the user's word. That's the same trust as `commit`, which an agent can also run.

**4.4 The core never chooses.** The read lists the machines that can make a body, in the shop's order (the user's order of preference), and the orientations each can make it in. The agent proposes from that list. The core proposes nothing: a rule choosing between machines (cheapest, fastest, nearest) would be a heuristic with no input to be exact about.

### Decision 5. The command API, MCP, and the app

Options:

- **(a) Three new commands, and `make` as a field:**
  - `shop`, a read of the machines a directory's documents are checked against, from a session's document or a directory, so no document is needed;
  - `shop_write`, the whole machine list written to a shop file by its path, through its gate, guarded by the digest last read;
  - `manufacturability`, a read of each body against each machine;
  - `make`, set by `set_field` and `add_feature`.

  Each is a tool over MCP. The CLI's shop commands go through them. The app gets a machine dialog and a body's *Make* section, prototyped first.
- **(b) Typed machine edits** (`machine_add`, `machine_set`, `machine_remove`) instead of `shop_write`. That's three more tools in every agent's context (docs/mcp.md's *Size*: 47 tools, about 110 KB), for a list of a few machines that's cheap to write whole.
- **(c) An `assign_machine` command** instead of a field. That's another tool, and the record would sit outside the feature edits `undo`, `diff`, and the reload banner already cover.

**Recommended: (a).** Section 5 gives the requests, results, and errors, section 6 the MCP tools, and section 7 the app's outline.

### Decision 6. Where it goes, and its steps

Options:

- **(a) A milestone of its own, after M6 closes, before the features M6's open decision 1 moves out of M6** (draft, sweep, loft, helix). Its first slice needs nothing they bring. MK.1 frees a seam the app has today. MK.4's normals are the analysis the draft feature will want anyway, so draft's port note can study them beside FreeCAD's draft.
- **(b) After the rest of stage 1's features.**
- **(c) Its first steps (MK.1 to MK.3) beside M6's last steps, now.** They'd conflict with M6's PRs in `tools.json`, `warning-codes.txt`, and the schema, which M6 is changing step by step.

**Recommended: (a).** It's ten PRs (section 8), smaller than M6. Its number (M7, with the features after it, or M8) follows how the maintainer settles M6's open decision 1. Until then its steps are named MK.N.

## 3. The shop file

`silico-shop.json`: strict JSON, read by Silico's own reader with a document's rules for numbers (lengths and angles exact, no NaN, no `-0`; ARCHITECTURE.md, *Numbers in the file*). It's written in a document's canonical form (D7: keys in schema order, an object or array on one line when it holds no object and one member a line otherwise, LF, a trailing newline), so `silico fmt` formats it and git diffs it a machine to a line. A machine holding no object (a printer, a cutter) is one line, and a mill, whose `tools` are objects, is a member a line, each tool on a line:

```json
{
  "silico_shop": 1,
  "units": {"length": "mm", "resolution": "1nm"},
  "machines": [
    {"id": "k3m9x0a7", "name": "Prusa MK4", "process": "fdm", "build_volume": [250, 210, 220], "max_overhang": 45, "supports": true, "note": "0.4 mm nozzle"},
    {
      "id": "r7tq2c5d",
      "name": "Shapeoko 4",
      "process": "mill_3axis",
      "travel": [400, 400, 75],
      "sides": "top_and_bottom",
      "tools": [
        {"diameter": 3.175, "reach": 12, "end": "flat"},
        {"diameter": 6, "reach": 20, "end": "flat"}
      ]
    },
    {"id": "w4hv8n2p", "name": "Laser", "process": "laser", "bed": [600, 400], "thicknesses": [3, 6]}
  ]
}
```

**Fields.** Every field a process has is required and written; only `note` is optional (D6).

| Field | Processes | Rule |
|---|---|---|
| `silico_shop` | | `1` |
| `units` | | As a document's: version 1 takes only millimetres at 1 nm |
| `machines` | | 0 to 64 machines, in the user's order, which is their order of preference (decision 4.4). Never sorted |
| `id` | all | 8 lowercase Crockford base32 characters, unique in the shop, random, as a feature's (M2.1's *IDs*: digits and letters but i, l, o, and u). `shop_write` makes one for a machine given without it, from the generator `add_feature`'s IDs come from, which tests seed, so two branches that each add a machine don't make the same ID. Their texts still conflict where both append, as appended features do; the order is the user's preference, so that conflict is theirs to settle |
| `name` | all | A string, 1 to 200 characters. Not unique |
| `process` | all | `fdm`, `sla`, `mill_3axis`, `laser`, or `waterjet` |
| `build_volume` | `fdm`, `sla` | Three `Length`s, each above 0 and at most a kilometre: the machine's X, Y, Z |
| `max_overhang` | `fdm`, `sla` | An `Angle` from 0 to 90: the steepest a downward face may lean from vertical without support, as SolidWorks Print3D's "angle from vertical" |
| `supports` | `fdm`, `sla` | `true` if the user prints supports. Then an overhang is advice (`needs_support`); `false` makes it a limit (`overhang`) |
| `travel` | `mill_3axis` | Three `Length`s, as `build_volume` |
| `sides` | `mill_3axis` | `top` (one setup, the tool from +up) or `top_and_bottom` (a second setup with the part flipped about the machine's X, the tool from −up) |
| `tools` | `mill_3axis` | 1 to 64 tools, each `diameter` (a `Length` above 0), `reach` (a `Length` above 0: its usable length below the holder), and `end` (`flat` or `ball`). In the user's order |
| `bed` | `laser`, `waterjet` | Two `Length`s, the machine's X and Y |
| `thicknesses` | `laser`, `waterjet` | 1 to 64 `Length`s above 0, none repeated: the sheets the user stocks. A set, read in any order and written ascending, as M3.2's D5 writes a sketch's lists sorted, so two edits of it merge as text |
| `note` | all | As a feature's note |

**The gate** refuses each problem at its path, as the document's gate does (`machines.r7tq2c5d.tools.1.diameter`), each problem's `feature` `null`. A shop with problems isn't used: checks don't run against it, `manufacturability` is refused, and `check` warns `shop_invalid` (section 5.4).

**Limits.** These join M4.1 §6's table: a shop's text at most 1 MiB, 64 machines, 64 tools or thicknesses a machine. Past any of them is `invalid_input`, naming the field.

## 4. The checks

Each rule reads the model's kept data (the body's tight box, its description, and, from MK.4, its face facts) and the shop. A rule never asks a worker itself: MK.4's facts are asked once for each body's last solid and kept, as a description is. So a read of one revision against one shop's bytes gives the same answer every time.

### 4.1 Orientations

An orientation is `{"up": U, "x": X}`, where `U` is one of `+x`, `-x`, `+y`, `-y`, `+z`, `-z` and `X` one of those perpendicular to `U`. The machine's +Z is the body's `U`, its +X the body's `X`, and its +Y is Z × X. The 24 are always taken in one order:

- `up` in the order `+z`, `-z`, `+x`, `-x`, `+y`, `-y`;
- within each, `x` in the order `+x`, `+y`, `+z`, `-x`, `-y`, `-z`, leaving out the two parallel to `up`.

The first, `{"up": "+z", "x": "+x"}`, is **as modelled**.

### 4.2 Rules

Each rule is given for a body in one orientation, with u the machine's +Z as a body direction, and n a face's outward normal.

- **`too_big`** (a limit; `fdm`, `sla`, `mill_3axis`). The box's sizes along the machine's X, Y, and Z (from the fingerprint's `bbox`, in nanometres) are each compared with `build_volume` or `travel`, in nanometres. Each must be at most the machine's. Exact: integers.
- **`overhang`** (a limit) or **`needs_support`** (advice) (`fdm`, `sla`). A face with an outside where n·u < 0 leans from vertical by φ = asin(−n·u). It's flagged when φ > `max_overhang` + 1e-12 rad anywhere on it. A face whose normal is −u within 1e-12 rad and whose plane lies at the box's lowest point along u, within 1e-7 mm, is on the bed and isn't flagged. A face's n·u is known exactly:
  - on a plane (its normal);
  - on a cylinder whose axis is parallel to u (zero);
  - on a cone whose axis is parallel to u (constant, its sign from the surface's frame and the face's orientation, MK.3).

  Any other face is `not_checked` until MK.4. The flag's elements are the faces. Its cause gives the steepest φ, to a nanodegree.
- **`undercut`** (a limit; `mill_3axis`). The cutting directions are d = u for `top`, and also −u for `top_and_bottom`. A face is reachable from d when n·d ≥ −1e-12 everywhere on it (a vertical wall is cut by the tool's side). It's flagged when no cutting direction reaches it. A face's n·d is known as for overhangs, and any other face is `not_checked` until MK.4. Faces reachable by normal but shadowed by material aren't judged until the visibility read (section 9). The flag says so in its cause, so a pass claims only what's checked.
- **`inside_radius_too_small`** (a limit; `mill_3axis`). A concave cylinder whose axis is parallel to a cutting direction (within 1e-12 rad), of radius r, needs a tool whose radius is at most r. It's flagged when the smallest tool's radius exceeds r. Concave means the face's outward normal points toward its axis: the cylinder's frame says which way its surface's normal points (outward from the axis in a right-handed frame, inward in a left-handed one), and the face's orientation turns it round where reversed. Holes are concave cylinders, and drills are tools, so a hole smaller than every tool is flagged too.
- **`not_flat`** (a limit), and **`thickness_not_stocked`** (a limit) (`laser`, `waterjet`). The sheet's normal is u.
  - Every face must be one of:
    - a plane whose normal is ±u, lying in the box's lowest or highest plane along u, within 1e-7 mm;
    - a plane whose normal is perpendicular to u;
    - a cylinder whose axis is parallel to u (a straight cut side).
  - Any other plane is `not_flat`, naming it: a step, a pocket, a slope. So is a cone, a sphere, a torus, or a cylinder whose axis isn't parallel to u: a face of one of these with any area has normals off the plane perpendicular to u, which no 2D cut makes. Any other face (an extrusion, a B-spline) is `not_checked`.
  - The thickness is the box's size along u, which must equal one of `thicknesses`, exactly in nanometres. Otherwise `thickness_not_stocked` names the top and bottom faces, with the thickness and the nearest stocked sheets in its cause.
- **`too_big` on the bed** (`laser`, `waterjet`). The box's sizes along the machine's X and Y are at most `bed`'s.
- **`not_checked`** (neither limit nor advice). Each element a rule couldn't judge, with the rule in its message.

**MK.4 adds**, from its face facts:

- **Curved faces** in `overhang`, `undercut`, and `not_flat`: a face's normal extremes, computed in the core where its parameter box is its exact range (decision 2.2). Any other face stays `not_checked`.
- **`sharp_inside_corner`** (a limit; `mill_3axis`): a straight edge parallel to a cutting direction whose two faces meet concave, as the core finds from their normals at its middle and its direction. No end mill leaves a sharp inside corner.
- **`beyond_reach`** (a limit; `mill_3axis`): a concave cylinder parallel to a cutting direction d, of radius r. Its depth is the box's highest point along d less the face's lowest, from its tight box. It's flagged when no tool of radius at most r has a `reach` at least that depth.
- **Ball tools:** a concave face that isn't parallel to a cutting direction is cut only by an `end: ball` tool whose radius is at most the face's least concave radius.

### 4.3 Verdicts

**In one orientation**, a body and a machine are:

- `not_makeable` if any limit is flagged;
- otherwise `not_checked` if any element is;
- otherwise `makeable`.

Advice never changes the verdict.

**A machine's verdict** for a body is the best over its 24 orientations: `makeable` before `not_checked` before `not_makeable`. Its `orientations` are those in which it's `makeable`, in section 4.1's order.

**The flags a machine shows** are those of one orientation:

- the one the request names;
- else the body's recorded orientation, if the body is recorded to this machine;
- else *as modelled*.

So an answer is the same every time, and an agent asks for any other orientation by name.

## 5. The commands

Each is on the wire as exact JSON in M4.1's envelope, and is strict (M4.1 §2). Errors are only those every read or edit has, unless listed. Each reads the shop's file when it's called, on the core's thread, never the UI's (a small read: at most 1 MiB). In a server, every path below goes through `file::Workspace`.

### 5.1 `shop` (MK.2)

A read of the shop a directory's documents are checked against, found as decision 1.1 says: from the session's document's directory, or from `dir`. Exactly one of `session` and `dir` is given, the other `null`. A session needs no saved file for `dir`, and `dir` needs no session at all, so a shop can be read and set up in a repository with no part yet.

Request:

```json
{"session": "s1", "dir": null}
```

or:

```json
{"session": null, "dir": "parts/printed"}
```

`dir` is relative to the workspace in a server, and any directory in the app and the CLI.

Result:

```json
{
  "path": "silico-shop.json",
  "digest": "5d41402abc4b2a76b9719d911017c592ae8f8e1b5a7c3d2e9f0a1b2c3d4e5f60",
  "machines": [ ... ],
  "problems": [],
  "problems_total": 0
}
```

- `path` is relative to the workspace, or absolute outside one (the app, the CLI). It's `null` where no shop is found, with `digest` `null` and `machines` `[]`.
- `digest` is the SHA-256 of the file's bytes.
- A shop the gate refuses still answers, with its machines as read where they read, and every problem in `problems`. Its `machines` are `[]` if it isn't JSON.

Errors: `invalid_input` naming `session` for an untitled session ("give `dir`: an untitled part has no directory yet"), or naming `dir` for a directory that isn't one or is outside the workspace.

### 5.2 `shop_write` (MK.2)

The whole machine list, written to one shop file by its path, checked by the shop's gate, and written in canonical form. It needs no session.

It's a file of its own, so it's outside every session's transaction and undo stack: it writes at once, inside a transaction or out, and `rollback` and `undo` don't take it back. Its answer holds the list it replaced (`before`), so one more `shop_write` of `before` with the new `digest` restores it. The app's dialog has its own OK and Cancel.

Request:

```json
{"path": "silico-shop.json", "digest": "5d41402abc4b2a76b9719d911017c592ae8f8e1b5a7c3d2e9f0a1b2c3d4e5f60", "machines": [ ... ]}
```

- `path` is the file: `shop`'s `path`, or a new `silico-shop.json` in any directory (a subdirectory's own shop, beside an ancestor's).
- `digest` is the one `shop` gave for that file, or `null` to create it where it doesn't exist.
- A machine without an `id` is given a random one.

Result:

```json
{"path": "silico-shop.json", "digest": "9f2c41d07e8b3a5c6d2e1f0a9b8c7d6e5f4a3b2c1d0e9f8a7b6c5d4e3f2a1b0c", "written": true, "machines": [ ... ], "before": [ ... ]}
```

- `written` is `false` where the canonical text is byte for byte the file's already.
- `machines` is the list as written, each with its `id`.
- `before` is the list the file held, or `null` where it was created.

Errors:

- `conflict`: the file's digest isn't `digest` (someone changed it since it was read), or `digest` is `null` and the file exists. Its suggestion is to read `shop` again.
- `invalid_input`:
  - at each field's path, as the gate's problems;
  - `path` for a file not named `silico-shop.json`, a directory, or a path outside the workspace.

It's written as a document is, safely (`file`: a temporary file renamed over it). It belongs to no session, so no session's own-write rule applies and no reload banner shows: every session whose document finds that shop sees the write in `status.shop` at its next comparison (section 5.5).

**The CLI** goes through these two (invariant 3). `silico check silico-shop.json` is `shop` of the file's directory, its problems printed as a document's are. `silico fmt silico-shop.json` is that read, then `shop_write` of its `machines` with its `digest`, refused while it has problems.

### 5.3 `manufacturability` (MK.3)

A read of the model named. Like the other reads, `model` is `current` or `published` (M4.1 §2).

Request:

```json
{"session": "s1", "model": "current", "feature": null, "machines": null, "orientation": null, "limit": 0}
```

- `feature` is a body, by its last feature or its first, or `null` for every body.
- `machines` is a list of machine IDs, or `null` for all, in the shop's order.
- `orientation` is `{"up": ..., "x": ...}`, or `null` (section 4.3).
- `limit`, 0 to 100, is how many of each flag's `elements` are listed; `elements_total` always counts them all. With 0, an answer gives every verdict and flag at a few hundred bytes a machine. A flag's elements are then read for the machine and orientation wanted, with a `limit`.

Result, for docs/mcp.md's bracket (its box 60 × 40 × 50, its names as that session gives them) against section 3's shop, as MK.3 judges it, with `"limit": 100`:

```json
{
  "model": {"revision": 14},
  "shop": {"path": "silico-shop.json", "digest": "5d41402abc4b2a76b9719d911017c592ae8f8e1b5a7c3d2e9f0a1b2c3d4e5f60"},
  "bodies": [
    {
      "body": "p0000001",
      "feature": "f0000001",
      "box": [0, 0, 0, 60, 40, 50],
      "make": null,
      "makeable_on": [],
      "machines": [
        {
          "machine": "k3m9x0a7",
          "name": "Prusa MK4",
          "process": "fdm",
          "verdict": "not_checked",
          "orientation": {"up": "+z", "x": "+x"},
          "orientations": [],
          "flags": [
            {"code": "not_checked", "message": "3 faces' overhang can't be judged yet: their normals vary across them, and only a plane's, or a cylinder's or cone's about the up axis, are known", "feature": "f0000001", "elements": ["f0000001.fillet.Face(G p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000004))", "h0000002.pocket.Face(G s0000003.sketch.Edge.cb000001)", "h0000002.pocket.Face(G s0000003.sketch.Edge.cb000002)"], "elements_total": 3, "parameter": "machines.k3m9x0a7.max_overhang", "cause": "a cylinder about y, and two about x, with +z up", "suggestion": "read the verdict as unknown, never as makeable; MK.4's face facts judge these", "candidates": [], "ranking": [], "advice": null}
          ],
          "flags_total": 1
        },
        {
          "machine": "r7tq2c5d",
          "name": "Shapeoko 4",
          "process": "mill_3axis",
          "verdict": "not_checked",
          "orientation": {"up": "+z", "x": "+x"},
          "orientations": [],
          "flags": [
            {"code": "not_checked", "message": "3 faces' reach from the top and bottom can't be judged yet: their normals vary across them, and only a plane's, or a cylinder's or cone's about the up axis, are known", "feature": "f0000001", "elements": ["f0000001.fillet.Face(G p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000004))", "h0000002.pocket.Face(G s0000003.sketch.Edge.cb000001)", "h0000002.pocket.Face(G s0000003.sketch.Edge.cb000002)"], "elements_total": 3, "parameter": "machines.r7tq2c5d.sides", "cause": "a cylinder about y, and two about x, with +z up", "suggestion": "read the verdict as unknown, never as makeable; MK.4's face facts judge these", "candidates": [], "ranking": [], "advice": null}
          ],
          "flags_total": 1
        },
        {
          "machine": "w4hv8n2p",
          "name": "Laser",
          "process": "laser",
          "verdict": "not_makeable",
          "orientation": {"up": "+z", "x": "+x"},
          "orientations": [],
          "flags": [
            {"code": "not_flat", "message": "4 faces aren't a flat part's with +z up: a cut makes only faces across the sheet and the sheet's own two", "feature": "f0000001", "elements": ["f0000001.fillet.Face(G p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000004))", "h0000002.pocket.Face(G s0000003.sketch.Edge.cb000001)", "h0000002.pocket.Face(G s0000003.sketch.Edge.cb000002)", "p0000001.pad.Face(G s0000001.sketch.Edge.na000003)"], "elements_total": 4, "parameter": "machines.w4hv8n2p", "cause": "a plane facing +z at z = 5, between the part's bottom at 0 and its top at 50; a cylinder about y; two cylinders about x", "suggestion": "make the part one thickness, its holes and sides straight through it, or make it on another machine", "candidates": [], "ranking": [], "advice": null},
            {"code": "thickness_not_stocked", "message": "the part is 50 thick with +z up, and the Laser's sheets are 3 and 6", "feature": "f0000001", "elements": ["p0000001.pad.Face(G s0000001.sketch.Edge.na000001)", "p0000001.pad.Face(G s0000001.sketch.Edge.na000005)"], "elements_total": 2, "parameter": "machines.w4hv8n2p.thicknesses", "cause": "50 is past the thickest sheet, 6", "suggestion": "make the part a stocked thickness, or add the sheet to the machine", "candidates": [], "ranking": [], "advice": null}
          ],
          "flags_total": 2
        }
      ]
    }
  ]
}
```

Nothing here warns in `check`: the printer and the mill are `not_checked`, not `not_makeable`. After MK.4, the printer's verdict is `makeable` in this orientation, with `needs_support` on the upright holes' walls (each leans 90° at its top) and the fillet judged reachable. The mill's is `not_makeable`: the upright holes face away from the top and the bottom both, and the fillet needs a ball of radius at most 5, which a shop of flat tools doesn't have.

- `body` is the chain's first feature (where `make` is written), and `feature` its last (whose solid is judged, and which `timeline`'s `bodies` names).
- `box` is the fingerprint's tight box, as MK.1 gives `mass_properties` it.
- `make` is the body's record, or `null`.
- `orientation` is the orientation whose flags are shown.
- `makeable_on` lists the machines whose verdict is `makeable`, in the shop's order.
- Each machine's `flags` are the first 100 of that orientation's, in rule order (section 4.2's), then by their first element's name, with the total.
- `shop` is `null` where none is found: `bodies` are listed with `machines` `[]`.

A box too big, against a printer of 50 × 50 × 50 (`z9xq3r6t`, "Mini"):

```json
{"code": "too_big", "message": "the body's box, 60 × 40 × 50, doesn't fit Mini's build volume, 50 × 50 × 50, with +z up and +x along its x", "feature": "f0000001", "elements": [], "elements_total": 0, "parameter": "machines.z9xq3r6t.build_volume", "cause": "it fits in none of the 24 square orientations: its longest side, 60, is longer than the build volume's longest, 50", "suggestion": "make it smaller, split it, or make it on a larger machine", "candidates": [], "ranking": [], "advice": null}
```

Errors:

- `invalid_input` names `feature` (not a body), `machines` (an ID the shop doesn't have, with the shop's IDs as candidates), `orientation` (an `x` parallel to `up`), or `limit` (past 100).
- A shop with problems refuses the read as `invalid_input` naming `shop`. Its problems are `shop`'s to list, and its suggestion says to read them.

### 5.4 `make`, and `check`'s warnings (MK.5)

**The field.** It's written on a body's first feature, immediately before `note` (after the type's own fields):

```json
"make": {"machine": "k3m9x0a7", "up": "+z", "x": "+x", "confirmed": false}
```

The gate checks its shape only: an ID's form, `up` and `x` from section 4.1, and `x` perpendicular to `up`. It never checks where the field stands, nor the shop, which is another file (decision 4.1).

The field is set as `note` is:

```json
{"session": "s1", "revision": 12, "feature": "p0000001", "field": "make", "value": {"machine": "k3m9x0a7", "up": "+z", "x": "+x", "confirmed": false}}
```

`"field": "make.confirmed", "value": true` confirms it, and `"value": null` removes it. It reaches no feature, so its commit writes no fingerprint. The outline adds a line under the feature:

```
make: k3m9x0a7, +z up, +x along x, proposed
```

The last word is `confirmed` once it's confirmed. The outline is the document's alone, so it names the machine by ID. The read gives its name.

**`check`'s answer** gains `shop`, `{"path": ..., "digest": ...}` or `null`: the shop its warnings were judged against, read when `check` is called. Two `check`s of one revision differ only where this differs. `silico check --json`'s line gains the same `shop`, so CI's output says which shop it judged against.

**`check`'s warnings**, appended to `warning-codes.txt` in this order. Each is in the timeline's order, as warnings are (M4.1 §2). Each judges a record the same whether it's proposed or confirmed (decision 4.3).

- **`no_machine_can_make`**: a body with no `make`, in a shop of at least one machine, whose every machine's verdict is `not_makeable`.
  - Its `feature` is the body's first.
  - Its message: "p0000001's body can't be made on any of the shop's 3 machines".
  - Its cause: each machine's first limit flag in its first orientation, joined by "; ".
  - Its suggestion: "read manufacturability for each machine's flags; change the part, or add a machine that can make it".
- **`machine_cannot_make`**: a body whose `make` names a machine in the shop that's `not_makeable` in the recorded orientation.
  - Its elements are the flags' elements (the first 100, all counted).
  - Its parameter is `make`.
  - Its cause is the first flag's message.
- **`machine_not_in_shop`**: `make.machine` names no machine of the shop, or there's no shop. Its parameter is `make.machine`. Its suggestion is to read `shop`, then set `make` to one of its machines, or remove it.
- **`make_not_a_body`**: a `make` on a feature that doesn't start a built body: it has a base, it's suppressed, a boolean consumes its chain as a tool, or it's a sketch. Its parameter is `make`. Its suggestion names the body's first feature where there is one ("record the machine on p0000002, this body's first feature, and remove it here"), or says to remove it.
- **`shop_invalid`**: a shop is found and its gate refuses it, so no machine is checked. Its parameter is `null`, its cause the first problem, and its suggestion to read `shop`.

`not_checked` never warns: `check` claims nothing about a part it couldn't judge, and the read says what wasn't judged.

### 5.5 `status` and the disk watch (MK.2)

`status` gains `shop`: `{"path": ..., "digest": ...}` or `null`, for the shop found from the session's document, updated by the disk watch's comparison as it compares the document's file (M5.4). The app re-reads `manufacturability` when the digest changes, as it re-reads a model's reads when one is published.

## 6. Over MCP (MK.6)

**The tools.**

- `shop` and `manufacturability`: read-only (`readOnlyHint` true). Both take a slot and run off the caller's thread like other reads: `shop` walks directories and reads a file, which must never hold up the thread that answers `cancel` and `status`.
- `shop_write`: an edit (`destructiveHint` false, `idempotentHint` true).

`tools/list` gains three tools, each with the step that adds its command (the server lists every command, so `tools.json` changes in MK.2 and MK.3). `add_feature`'s and `set_field`'s schemas gain `make`, and `check`'s output schema `shop` (MK.5). MK.6 records the growth, as M6.5 did.

**The server's `instructions`** gain one line, `MAKE`, after the hole's:

> If the user has machines, the project's shop lists them (`shop`), each with its limits. Check that each part can be made: `manufacturability` lists the machines that can make each body, in the user's order, and what stops the rest; ask with `limit: 0` first, then for the elements of the flags you'll act on. Record the machine you propose on the body's first feature with `set_field` of `make` (`machine`, `up`, `x`, and `confirmed: false`), and set `confirmed: true` only when the user has said so. `check` warns of a body no machine can make.

**docs/mcp.md** gains a workflow row after *Drill holes*:

| Step | Tools |
|---|---|
| Make it | `shop` (`session`, or `dir` with no part needed): the `silico-shop.json` the directory's documents are checked against, found in the nearest directory up to the repository's root and never outside the workspace, each machine's process and limits. `shop_write` (`path`, the `digest` `shop` gave or `null` for a new file, and the whole `machines` list): a file of its own, written at once; `rollback` and `undo` don't take it back, so its answer's `before` is the list to write back. `manufacturability` (`feature`, `machines`, `orientation`, each `null` for all, and `limit`, the elements listed a flag, 0 for counts only): for each body, the machines that can make it (`makeable_on`, in the user's order), each machine's `verdict` (`makeable`, `not_checked`, `not_makeable`), the orientations it can make it in (`up` and `x`, the body's axes that face the machine's +Z and +X), and its flags in one orientation, each naming its faces or edges. `not_checked` means a rule couldn't judge an element (named): never take it as makeable. Record the choice with `set_field` of `make` on the body's first feature, `confirmed: false` until the user agrees. Give `--workspace` the repository's root if the shop is there. |

## 7. The app (outline, for the prototype)

Prototype first: the pieces below are drawn in docs/design/m5-ui/ for the maintainer's approval (MK.8), then ported (MK.9). There's no Manufacture workspace, since Silico has no CAM. Fusion morphs its whole UI per workspace ("the entire UI morphs", fusion.md), and Silico adds a section and a dialog instead.

- **Machines dialog** (*Make > Machines…*, and the command search), laid out as Fusion's Machine Library (fusion.md, *Machines and manufacture*):
  - a left pane of places: *This project* (the shop file, its path shown), and later *My machines* (section 9);
  - a list of machines, in the shop's order, reordered by drag (the order is the preference);
  - a details pane of the selected machine's fields for its process.

  It reads with `shop` (from the open document, or, from the start page, a folder the platform's dialog picks: `dir`), and OK writes with `shop_write`; Cancel leaves it. A conflict shows the shop's new text and offers to reload.
- **A body's *Make* section** in the properties pane, when a body is selected or its row in the browser:
  - the recorded machine and orientation, marked *Proposed* until confirmed, with *Confirm* and *Change…*;
  - then each machine's verdict, in the shop's order.

  A flag is a row, as the error card's are. A click selects its elements in the canvas, as *What's Wrong* does.
- **The browser** shows each body's machine after its name, from `manufacturability`, never from `timeline`: the outside tone while proposed, plain once confirmed, and the error tone where the recorded machine can't make it. **What's Wrong** lists `check`'s five shop warnings under a group of their own, *Making*, each row selecting its body, since the timeline's marks don't count them (decision 3).
- **The canvas:** with the *Make* section open, the recorded machine's build volume or travel is drawn as a box in the recorded orientation (Fusion's additive browser toggles *Platform* and *Build Volume*, and Print3D draws "a transparent box"). A selected flag's faces are tinted. SolidWorks Print3D draws what doesn't fit "in red", and Fusion's *Arrange* highlights a component left outside "red on the canvas".
- **No modal checks:** every read runs on the core's threads, and the section shows its last answer while a new one runs (invariant 4).

## 8. Steps

| Step | Needs | Builds | Done when |
|---|---|---|---|
| MK.0 This design | | This document, its decisions taken | The maintainer approves it, vetoing or taking each decision |
| MK.1 The box in `mass_properties` | MK.0 | **#602's item:** `mass_properties`' `bodies` gain `box`, the fingerprint's tight box (`[Length; 6]`, as `bbox` writes it). The app's document *Size* reads it, and its `SEAM` goes. **Protected:** `commands/mass_properties.json`, its example, and `tools.json` | **By hand:** the bracket's box is `[0, 0, 0, 60, 40, 50]`, and a 10 mm cube's at (5, 5, 5) is `[5, 5, 5, 15, 15, 15]`. **The app:** *Size* shows with the viewport's read refused (the seam's case: an eye inside a solid) |
| MK.2 The shop | MK.0 | **The file:** `silico-shop.json`, read strictly, written canonically, checked by its gate (section 3). Found as decision 1.1 says, through `file::Workspace` in a server. **The commands:** `shop` and `shop_write` (sections 5.1, 5.2), and `status.shop` (5.5). **The CLI:** `silico check` and `silico fmt` of a shop file, through those commands. **Protected:** a new `shop-schema.json`; `commands/shop.json`, `commands/shop_write.json`, and their examples; `commands/status.json`; `commands/version.json`'s `Limits`; `tools.json` (the two tools) | **Round trip:** section 3's example is read and written back byte for byte, and `thicknesses` `[6, 3]` is written `[3, 6]`. **The gate:** a `diameter` of 0, a repeated ID, a 65th machine, and `max_overhang` 91 are each refused at their path. **IDs:** a machine written without an `id` gets one of the alphabet, and its answer gives it. **The lookup:** a shop in the repository's root is found from a document two directories down; one beside the document wins; a `.git` boundary stops the walk. **A server** on a workspace below the repository's root finds no shop above it, looks no name up there (held to `Workspace`'s own test of a walk), and refuses a shop that's a link out of it; on a workspace with no `.git` inside, a shop at its root is found from a document two directories down. **No document:** `shop` and `shop_write` with `dir` and `path` work with no session open, and a subdirectory's shop is created beside an ancestor's. **Conflict:** a write with a stale digest is refused, and the file is unchanged. **Undo:** `shop_write` of `before` restores the file byte for byte |
| MK.3 The exact checks, and the read | MK.1, MK.2 | **`describe`** gains each analytic surface's frame (its x and y directions beside its axis, as OCCT holds them: a raw fact, as M6.3's orientation is; the cache's describe entries are keyed anew). **The rules** of section 4.2 that are exact today: `too_big`, `overhang` and `needs_support`, `undercut`, `inside_radius_too_small`, `not_flat`, `thickness_not_stocked`, `not_checked`. **The read**, `manufacturability` (section 5.3), with `limit`. **Protected:** a new `make-codes.txt`; `commands/manufacturability.json` and its examples; `tools.json` (the tool) | **Hand values:** (1) A block 60 × 40 × 50 (a rectangle padded) on a 50 × 50 × 50 printer is `too_big` in all 24, and on a 45 × 65 × 55 printer it's `makeable` in exactly `{+z, +y}`, `{+z, -y}`, `{-z, +y}`, `{-z, -y}`: only its 40 fits the machine's X, and then its 60 the Y and its 50 the Z. The bracket gives section 5.3's answer, byte for byte. (2) A T (stem x 15–25, z 0–30; bar x 0–40, z 30–40; padded 20 along y) with +z up flags exactly the bar's two undersides, 300 mm² each, at φ = 90°: `needs_support` with `supports: true`, `overhang` with `false`. With `-z` up it flags nothing. (3) The same T on a mill with `sides: top` is `undercut` on those two faces, and with `top_and_bottom` it isn't. (4) A 60 × 40 × 20 block with a 40 × 20 × 10 pocket whose vertical corners are filleted r 2: with tools of 6 mm only, `inside_radius_too_small` names the four fillet faces; with a 3.175 mm tool added (r 1.5875 ≤ 2), it passes. A 5 mm hole and a pocketed 5 mm boss's outside are told apart: the hole is concave, the boss's side isn't. (5) A 120 × 80 × 3 plate with four holes is `makeable` on the laser with `±z` up, and `not_makeable` with `±x` or `±y` up (`not_flat`, its holes' walls; `thickness_not_stocked`, 120 and 80). At 4 mm thick it's `thickness_not_stocked`, naming its top and bottom faces. A second 3 mm pad on part of it is `not_flat`, naming the step's face. (6) A 45° chamfer under `max_overhang` 45 passes. **Size:** with `limit: 0`, the bracket against a shop of 64 machines answers in under 64 KB. **Determinism:** every read twice, byte for byte, on both platforms |
| MK.4 Face facts for curved faces and corners | MK.3; a port note, `docs/ports/manufacturability.md` | **A kernel request** of its own (decision 2.2), asked by `manufacturability` and `check` for each body's last solid only, and only when a shop is found, its answer kept on the model and cached under the step's key beside its description: each face's parameter box and tight box; each edge's two faces, its curve's direction on each where it's a line there, and each face's outward normal at its middle. Raw facts from OCCT's own calls; the extremes and concavity computed in the core (invariant 2). **The rules:** curved faces in `overhang`, `undercut`, and `not_flat`; `sharp_inside_corner`; `beyond_reach`; ball tools | **Hand values:** a horizontal hole r 3 through a block, +z up, has φ = 90° at its top; a vertical one none. The bracket's inside fillet (a quarter cylinder r 5, axis y), +z up, is reachable from +z and needs a ball of r ≤ 5. The pocket of MK.3 (4) without fillets flags its four vertical edges `sharp_inside_corner`. A blind hole r 3, 30 deep from the top, on a mill with `sides: top` and one 6 mm tool reaching 20, is `beyond_reach`. A hole through a 30° slanted face (its rim an ellipse) stays `not_checked`, never estimated, and so does a revolved sphere's face notched by a pocket. **Faults:** a kernel request that crashes leaves those rules `not_checked` naming the fault, and `check` still answers. **Cost:** a document with no shop asks nothing new (the fake kernel's call record); with one, one request a body, timed on the golden corpus and recorded |
| MK.5 The record, and `check`'s warnings | MK.3 | **`make`** in the document (section 5.4): read, written, its shape gated, set by `set_field` and `add_feature`, and its outline line. **`check`'s answer** gains `shop`. **The five warnings.** **Protected:** `document-schema.json` (`make` on every feature type, its shape); `warning-codes.txt` (five codes appended); `commands/check.json` (`shop`, and the generated code enum); `commands/add_feature.json`, `set_field.json`, `remove_feature.json` (the feature schema they snapshot); the warnings' examples; the CLI's `check-line.json` (`shop`) | **Round trip:** a document with `make` reads and writes back byte for byte. **Never refused over a record:** `move_feature` of another body's pad before a recorded first feature is taken, and `check` warns `make_not_a_body` naming the new first feature; so do a `set_field` of its `base`, a suppression of it, a boolean consuming its chain, and a `make` on a sketch. **Warnings:** the bracket in a shop of only the Mini warns `no_machine_can_make`. Recorded to the Mini, proposed or confirmed, it warns `machine_cannot_make`, not `no_machine_can_make`. Recorded to an ID the shop lacks, `machine_not_in_shop`. With a shop whose JSON is cut short, `shop_invalid` and nothing else of these. **The shop named:** `check` at one revision, before and after a shop edit, differs in `shop.digest` and its warnings alone, and `silico check --json`'s line names the shop. **The timeline:** a body recorded to a machine that can't make it has a `machine_cannot_make` warning in `check` and a `warnings` count of 0 in `timeline`. **No reach:** setting `make` writes no fingerprint and runs no rebuild (the fake kernel's call record is empty) |
| MK.6 Over MCP | MK.4, MK.5 | Section 6's `MAKE` line and docs/mcp.md row (the tools came with their commands). **The done test** (`crates/silico-cli/tests/make.rs`), a recorded session: an agent sets up a shop of a printer and a laser with `shop_write` before any part exists, designs the bracket and a 3 mm plate, reads `manufacturability` with `limit: 0` and then the flags it acts on, records each body's machine with `confirmed: false`, and `check` is clean. With the plate's pad changed to 4 mm, `check` warns `machine_cannot_make`. **Protected:** none: the `MAKE` line is the server's (`silico-mcp`'s instructions), outside `tools.json` | The session replays byte for byte, its IDs from the seeded generator. Its verdicts match MK.3's and MK.4's hand values |
| MK.7 The corpus | MK.4 | The rules run on the NIST corpus (`pixi run corpus`), each verdict recorded, as a sweep against crashes and hangs. No FreeCAD oracle exists for these rules (FreeCAD 1.1.3 has none). Expected values stay by hand | No rule panics, hangs, or exceeds its time on any corpus part, and two runs agree byte for byte |
| MK.8 The app's prototype | MK.5 | Section 7 drawn in docs/design/m5-ui/: the Machines dialog, the *Make* section, the browser's labels, and the volume box | The maintainer approves it |
| MK.9 The app | MK.8, MK.6 | The prototype ported: the dialog through `shop` and `shop_write`, the section and the browser's labels through `manufacturability`, *Confirm* through `set_field` | **Through `egui_kittest`:** the dialog's OK writes exactly what the typed `shop_write` would, byte for byte. *Confirm* writes `make.confirmed` true and nothing else. A flag's row selects its faces. An agent's `shop_write` updates an open dialog's list and the browser's labels through `status.shop`, without a frame waiting |

## 9. Later, and not in this design

Each is additive: a field, a rule, or a read that renames nothing and fails no document that works today.

- **The user's library** (decision 1(c)): machines kept per user, outside any repository (as Fusion's *My Machines* and FreeCAD main's asset directory), offered by the Machines dialog and to an agent as a list to copy into the project's shop. Checks still read only the project's file.
- **Any rotation** (decision 2.1(b)): the minimal box in any orientation, a new kernel read with its own determinism check.
- **Wall thickness** (`min_wall`): a new kernel read, high cost, with its own port note on how exact it can be.
- **Shadowed faces:** a visibility read for undercuts that face a cutting direction but lie behind material.
- **Six-sided milling, 4- and 5-axis, and lathes.**
- **Sheet metal:** after a sheet-metal feature.
- **SLS and MJF**, and trapped volumes for resin and powder, once hollow bodies exist.
- **Kerf, minimum hole size, and minimum feature size** for cutting.
- **Materials,** costing, time estimates, and nesting.

## 10. Protected changes

Listed for the maintainer and **not made** in this PR. Each lands with the step named, by addition, with the maintainer's approval on that step's PR.

1. **`crates/silico-core/tests/contract/commands/mass_properties.json`** (MK.1): `bodies` items gain `box`, required, its description "the solid's tight bounding box, its lowest corner then its highest, as its fingerprint's `bbox`". Its example gains it.
2. **New `crates/silico-core/tests/contract/shop-schema.json`** (MK.2): section 3's file.
3. **New `commands/shop.json` and `commands/shop_write.json`**, with examples (MK.2). **`commands/status.json`** gains `shop` (MK.2). **`commands/version.json`**'s `Limits` definition and its example gain the shop's three limits (MK.2). Each step that changes a command's shape bumps `api` by its rule ("one more for each change to a shape that an older client could misread"), as the maintainer settles on that step's PR.
4. **New `make-codes.txt`** (MK.3): `too_big`, `overhang`, `needs_support`, `undercut`, `inside_radius_too_small`, `not_flat`, `thickness_not_stocked`, `not_checked`, then `sharp_inside_corner` and `beyond_reach` appended in MK.4.
5. **New `commands/manufacturability.json`** and its examples (MK.3).
6. **`document-schema.json`** (MK.5): an optional `make` on every feature type, and a `Make` definition (`machine`, `up`, `x`, `confirmed`). Every document valid today stays valid.
7. **`warning-codes.txt`** (MK.5): `no_machine_can_make`, `machine_cannot_make`, `machine_not_in_shop`, `make_not_a_body`, `shop_invalid`, appended. With it, **`commands/check.json`** gains `shop` and its generated code enum, five new examples go in `commands/examples/warning/`, and the CLI's **`crates/silico-cli/tests/contract/check-line.json`** gains `shop`.
8. **`commands/add_feature.json`, `set_field.json`, `remove_feature.json`** (MK.5): the feature schema they snapshot gains `make`.
9. **`crates/silico-mcp/tests/contract/tools.json`**: `mass_properties`' output schema (MK.1); `shop` and `shop_write` (MK.2); `manufacturability` (MK.3); `add_feature`'s and `set_field`'s schemas, and `check`'s output schema by `shop` and the five codes (MK.5).
10. **`describe`'s cache entries** (MK.3) are keyed anew as the description grows, as M6.3's orientation was, and MK.4's face facts get cache entries of their own. No protected file holds them.

No error code is added: `conflict` and `invalid_input` cover the refusals.

**Not protected, but changed by the steps:**

- ARCHITECTURE.md's *Document model* gains a line on `make` and the shop file (MK.5).
- docs/design/m4.1-command-api.md: decision 28 and §5 gain `make` beside `name` and `note` among the fields whose edit reaches no feature, and §6's *Limits* table the shop's three limits (MK.2, MK.5).
- docs/design/m5.0-app.md: §7's timeline `warnings` count is the model's warnings, not `check`'s shop warnings, and What's Wrong gains the *Making* group (MK.5, MK.9).
- docs/cli.md gains the shop file (MK.2).
- docs/mcp.md gains section 6's row (MK.6).
- CLAUDE.md's status, as each step lands.

## 11. Determinism

M4.1 §10 holds, and:

- **Inputs:** a `manufacturability` or `check` answer is a function of the model (its revision) and the shop's bytes (its `digest`, given in the answer). Nothing reads the clock, a `HashMap`'s order, or the machine it runs on.
- **Numbers:** box fits compare integers in nanometres. Angles and directions are compared in `f64` with OCCT's fixed tolerances, through `libm`, never the platform's math.
- **Orders:**
  - machines in the shop's order;
  - orientations in section 4.1's order;
  - flags in section 4.2's rule order, then by their first element's name;
  - warnings as M4.1's are.
- **The kernel's additions** (MK.3's frames, MK.4's face facts) are raw facts from the deterministic recipe's worker, checked by `cross_platform_determinism` like every description.

## 12. For the maintainer

Each decision with its recommendation, for a veto or a nod:

1. **The machine list:** a committed `silico-shop.json` per project, found in the nearest directory up to the repository's root, and in a server never outside its workspace; a per-user library later, to copy from (1(b), 1.1(i)).
2. **The machine model:**
   - the 24 square orientations;
   - five processes (`fdm`, `sla`, `mill_3axis`, `laser`, `waterjet`), each limit a field only once a step checks it;
   - box fits, planar overhangs and undercuts, inside radii, and flat parts now, exact;
   - curved faces, sharp corners, and reach after a new kernel request of raw face facts, asked only for bodies when a shop is found;
   - wall thickness and shadowing later (2.1(a), 2.2).
3. **Flags:** a `manufacturability` read with every flag, paged by `limit`, and five `check` warnings for the verdicts that matter, `check` naming the shop it read. `not_checked` is never taken as makeable (3(b)).
4. **The record:** `make` on the body's first feature (machine, `up`, `x`, `confirmed`), its shape gated and its place only warned of, so no edit or merge is refused over it. The agent proposes with `confirmed: false`, the user confirms, and `check` judges a proposal as a confirmed record. The core never chooses (4.1(a), 4.3(i)).
5. **The API:** `shop` (by session or directory) and `shop_write` (by path), so a shop needs no part; `manufacturability`; `make` set as any field; three MCP tools. The app gets a Machines dialog and a body's *Make* section, prototyped first (5(a)).
6. **Placement:** a milestone of its own after M6, ten steps, MK.0 to MK.9 (6(a)).

Protected files the steps would change are listed in section 10; none changes here.
