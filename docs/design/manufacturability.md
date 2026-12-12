# Design: manufacturability (the shop, its checks, and each body's machine)

**Status: draft, for the maintainer (2026-12-12).** It answers Trevin's idea of 2026-11-27, written down as:

- the user lists the manufacturing processes and machines they have access to, each with its limits (bed size, work volume, and so on);
- Silico flags designs that can't be made on any of them;
- the agent labels which machine each part is made on.

The reason is Silico's purpose: an agent-native CAD should end in parts the user can actually make on their own equipment.

Nothing here is built. This document gives the decisions (section 2), each with its options and a recommendation, and then the design as recommended (sections 3 to 9): the file, the checks, the commands, MCP, the app, and the steps. Its sources are marked as follows:

- *M4.1 §N* and *decision N*: docs/design/m4.1-command-api.md. *M5.0 §N*: docs/design/m5.0-app.md. *M6.0 §N*: docs/design/m6.0-patterns.md. *D N*: docs/design/m2.1-document-format.md.
- *solidworks.md* and *fusion.md*: docs/ux/, whose *Manufacturability* sections this PR adds from SolidWorks' DFMXpress, Costing, and Print3D help and Fusion's Machine Library, Manufacture, and Inspect help.
- *FreeCAD*: the reference clone at `~/Git/FreeCAD`, main at `876271d660`. FreeCAD 1.1.3, Silico's reference, has no manufacturability checks outside CAM. Its main branch has since gained a CAM machine model (`src/Mod/CAM/Machine/models/machine.py`, `cdd9d685fe`, 2026-03-09, not in 1.1.3): one JSON file a machine (`.fcm`), kept in the user's asset directory (`Path.Preferences.getAssetPath() / "Machines"`), each linear axis with a `min_limit` and a `max_limit`, and a toolhead of type rotary, laser, waterjet, plasma, or wire EDM. It's cited where it bears on a decision; there's nothing to port.

It describes shapes and changes none. No schema, contract, or command changes with this PR. Section 10 lists the protected files the steps would change, for the maintainer, as M6.0 §11 does.

## Already decided

Cited, not reopened:

- **ARCHITECTURE.md's invariants.** The command API is the one way in, and every client is equal (3). Workers return raw facts, and the core decides every judgment (2). Documents are git-native text (6). Results are deterministic (5). Errors are structured, naming the elements at fault (9).
- **Check's warnings never fail anything** (M4.1 §2, *Warnings*; decision 17). A warning has an error's shape and a code from `warning-codes.txt`, protected.
- **The tight box.** Every built feature's fingerprint holds its solid's tight bounding box (`bbox`, `[Length; 6]`, to the nanometre), OCCT's `BRepBndLib::AddOptimal` without triangulation or tolerances, as FreeCAD's `Shape.optimalBoundingBox(False, False)` (ARCHITECTURE.md, *Fingerprints*). `mass_properties` doesn't return it. The app's document measures say so in a `SEAM` (`crates/silico-app/src/model_measures.rs`): "A box in `mass_properties`' answer would free it, a change of its contract (the maintainer's)". That is #602's open item, taken up here as MK.1.
- **Every face and edge is described once a rebuild** (M4.4, docs/design/m4.4-describe.md): a plane's outward normal and a point on it, a cylinder's, cone's, sphere's, or torus's axis and radii, a line's or circle's ends. These are kept on the model and in the cache, so a read asks no worker. M6.3 added each face's orientation (`FaceOrientation`).
- **A body** is the solid at the end of a chain of `base` links that nothing consumes. `timeline` lists the bodies by their last feature (M5.0 §7). A body has no object of its own until multi-body work.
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

- **(a) Per user, outside the repository.** For example `~/.config/silico/machines/`, as FreeCAD main's CAM keeps a `.fcm` per machine in the user's asset directory, and as Fusion's *My Machines > Local* keeps "machine definitions saved locally on your computer" (fusion.md, *Machines and manufacture*). The user lists their machines once, and every project sees them. But a check's result then depends on a file no commit holds. CI and a collaborator's clone see no machines, so `silico check` warns differently on each, and git shows nothing when a machine changes.
- **(b) Per project: a file in the repository, beside the documents.** It's committed, diffed, and reviewed like the parts it judges. A check's result is a function of committed text alone, so CI, a collaborator, and every client get the same warnings. Sharing it is committing it. An agent reads and writes it through commands, as it does a document. The cost: a user with one shop and many repositories copies the file into each.
- **(c) Both.** A per-user library to choose machines from, and the project's file, the only one checks read, which holds copies. This is Fusion's model. Its *Document* folder holds "machine definitions used in the current Fusion design file", and editing one there affects "only this instance of the machine definition". SolidWorks Costing's templates are likewise outside the part, while "Costing information for a specific part is contained in the SOLIDWORKS part file" (solidworks.md, *Manufacturability*).

**Recommended: (b) now, with (c)'s user library as a later addition.** (b) keeps every result a function of the repository's text (invariants 5 and 6). The library changes nothing in the file or the checks: it's a list to copy from (section 9).

**Sub-decision 1.1: finding the file.**

Options:

- (i) One fixed name, found in the nearest ancestor of the document's directory, stopping at the repository's root (the nearest directory holding `.git`). Outside a repository, only the document's own directory is searched. This is how `.editorconfig` and `rustfmt.toml` are found.
- (ii) Only at the repository's root.
- (iii) Named by a path in the document's header (a format change, and a path that breaks when either file moves).

**Recommended: (i)**, the name `silico-shop.json`. One shop at the repository's root serves every document in it, and a subdirectory can have its own. The lookup is the same for every client, so the app, the CLI, and MCP read one file for one document.

Two rules close the gaps:

- A server's workspace confines what it writes, never what it finds. `silico serve --workspace models/` reads a shop at the repository's root above it, but `shop_write` refuses to write outside the workspace.
- An untitled session has no directory, so it has no shop until its first save.

### Decision 2. The machine model, and what's checkable

**2.1 Orientations.** A part is judged in an orientation, which says which way is up on the machine.

Options:

- **(a) The 24 square orientations.** The machine's +Z is one of the body's six axis directions, and its +X one of the four perpendicular to it. This is exact from today's geometry, since every rule below reads normals and boxes along the body's axes.
- **(b) Any rotation.** A long bar fits a small bed on its diagonal. Fitting it needs the body's minimal box in any rotation: a new kernel read (OCCT's `BRepBndLib::AddOBB`, or a hull), with its own determinism check.

**Recommended: (a) now.** A part that fits only at a slant is judged as not fitting. The message says so ("in none of the 24 square orientations"), so the result is exact about what it claims. (b) comes later and is additive (section 9). SolidWorks Print3D's *Orient to Fit* turns the model only "about its axis normal to the print bed".

**2.2 The processes, their limits, and what each check costs.** For each process, the machine's fields are its limits. A field is in the schema only once a step checks it, so the file never holds a limit Silico silently ignores. M6.0 decided the same of grammar no feature makes: it's "surface no test can reach".

| Process (`process`) | Limits (fields) | Check | Exact from today's geometry? | Needs | Cost |
|---|---|---|---|---|---|
| FDM (`fdm`), resin (`sla`) | `build_volume` [x, y, z] | The body's box fits in an orientation | **Yes**: the fingerprint's tight box, in nanometres, an integer comparison | `mass_properties` returning the box (MK.1, a contract change) | Low |
| | `max_overhang` (an angle from vertical), `supports` | Each face facing down past `max_overhang`, not on the bed, is an overhang | **Planes: yes** (the normal). **Cylinders and cones whose axis is vertical: yes**, given each face's outward normal at one point (a cone's normal makes one angle with its axis everywhere). **Other curved faces: no** | Each face's outward normal at a point, in `describe` (MK.3, small). Each face's normal box, a new read (MK.4) | Low, then medium |
| | `min_wall` | The thinnest wall | **No** | A wall-thickness read: the least distance between two faces whose closest points face each other through material (`BRepExtrema` on pairs pruned by box), or rays from sampled points | High. Later (section 9) |
| | (resin) drain | A void with no way out traps resin | **No**, and no feature makes a closed void today (shell's hollow body waits) | A count of each solid's shells | Low, once hollow bodies exist. Later |
| 3-axis mill (`mill_3axis`) | `travel` [x, y, z] | The box fits the travel | **Yes**, as the build volume | MK.1 | Low |
| | `sides` (`top`, or `top_and_bottom`) | Undercut: a face facing away from every side the machine cuts from | **Planes: yes.** Cylinders and cones whose axis is parallel to a side's direction: yes, with MK.3's normal. **Other curved faces: no** | MK.3, then MK.4's normal box | Low, then medium |
| | | Shadowed: a face facing a side, but behind material | **No** | A visibility read (rays along the side's direction), as Fusion's *Accessibility Analysis* draws | High. Later |
| | `tools` [{`diameter`, `reach`, `end`}] | Inside radius: a concave cylinder parallel to a side's direction, of radius under the smallest tool's | **Yes**, given MK.3's normal (concave when the outward normal points to the axis) | MK.3 | Low |
| | | Sharp inside corner: a concave straight edge parallel to a side's direction | **No**: `describe` gives no edge's faces or convexity | Each edge's two faces and OCCT's concave, convex, or tangent type (`BRepOffset_Analyse`), in `describe` (MK.4) | Medium |
| | | Reach: a concave cylinder deeper below the top than any tool small enough to cut it reaches | **No**: needs each face's extent along the side | Each face's tight box, in `describe` (MK.4) | Low |
| Laser (`laser`), waterjet (`waterjet`) | `thicknesses` [..] | Flat: every face is perpendicular to the sheet's normal or lies in its top or bottom plane, and the thickness between those two planes is one of the stocked sheets | **Yes**, for every face today's sketch features make. A cylinder whose axis is the normal is a straight cut side. A cone, a sphere, a torus, or a cylinder at an angle to the normal always has normals off the sheet's plane, so it's exactly not flat (a taper or a curve no 2D cut makes). Extrusions and B-splines aren't judged (`not_checked`) | Nothing new | Low |
| | `bed` [x, y] | The flat part's box fits the bed | **Yes** | MK.1 | Low |
| Sheet metal | (later) | Bends, radii, flat pattern | **No** | A sheet-metal feature first | Later |

**Recommended:** the fields above, five process words, and the steps in section 8. The checks marked *Yes* come first (MK.3), the reads marked medium in MK.4, and the rest later. Two more choices are part of this recommendation:

- **The units are the document's.** Lengths are `Length` and angles `Angle`, exact, so a 3 mm sheet matches a 3 mm part exactly, never within a guess.
- **Tolerances are OCCT's,** used by FreeCAD too. Angles are compared to `Precision::Angular()` (1e-12 rad), so a 45° chamfer under a 45° limit passes, and a vertical wall faces neither up nor down. Distances along a direction are compared to `Precision::Confusion()` (1e-7 mm).

### Decision 3. What gets flagged, and how

Options:

- **(a) Every flag a `check` warning.** One call, as agents and CI already run. But a body is judged against each machine in up to 24 orientations. Every overhang and undercut face as a warning would bury the document's own warnings under the 100 listed (M4.1 §6, *Limits*).
- **(b) A read of its own, `manufacturability`, with every flag, and `check` warning only of the verdicts that mean a part can't be made as recorded.** Those are: a body no machine in the shop can make; a body whose recorded machine can't make it in its recorded orientation; a recorded machine the shop doesn't have; a recorded machine on a feature that doesn't start a body; and a shop that can't be read. This is DFMXpress's split. Its pane lists "Rules Failed and Rules Passed", and a failed rule's instance "highlights the problem area in the model", apart from rebuild errors (solidworks.md, *Manufacturability*).
- **(c) The read alone, nothing in `check`.**

**Recommended: (b).** `check` stays the one call that says whether anything is wrong, without growing by the size of a shop. The read gives the detail on demand. (c) leaves CI blind to an unmakeable part.

Each flag has an error's shape:

- `code`, from a new list, `make-codes.txt`;
- the `feature`, the body's last feature, whose solid was judged;
- the `elements` at fault, by stable name where they have one, the first 100 and the total;
- the `parameter`, the machine's limit, `machines.<id>.<field>`, by ID as M4.1's decision 15 names a sketch's members;
- the `cause`, with the numbers;
- a `suggestion`.

Flags never fail anything. A flag is either a **limit** (the machine can't make it) or **advice** (it can, with something extra: supports). Only limits decide a verdict. A rule that can't judge an element says `not_checked`, naming it, and the verdict is then `not_checked`, never `makeable`.

### Decision 4. How a body's machine is recorded

**4.1 Where.**

Options:

- **(a) In the document, as a field on the feature that starts the body** (the first feature of its chain, which has no `base`): `"make": {"machine": ..., "up": ..., "x": ..., "confirmed": ...}`. The chain's root stays the same as features are appended. Its last feature changes with every fillet, so a record keyed to it would move. `set_field` and `add_feature` write it as they write `note` (M4.1 §5: `note` set to `null` removes it), so no new edit command is needed. Removing the root removes its record with it, loudly: the body is then unassigned, and the read and the outline show it. Moving and suppressing need no new rule. It's a format change, approved by the maintainer as M6's were.
- **(b) In the document, a top-level `make` list** keyed by each body's root. The same data, but a removal or a timeline edit must rewrite its keys as `base` links are rewired (M5.0 §7), and `rewired` would have to report a change outside any feature.
- **(c) Outside the document**: in the shop file (by document path and body), or in a sidecar beside each document. The shop would change with every part, and a document's paths break when it moves. A sidecar splits one part's record across two files.

**Recommended: (a).** The record is a fact about the part, like a material, so it lives and diffs with the part. SolidWorks Costing keeps its information in the part file, and Fusion keeps each setup in the design. When bodies get objects of their own (multi-body work), the field moves to the body, by a format change then.

`make` doesn't reach any feature (M4.1 §5). It changes no fingerprint, no cache key, and no rebuild. It's a note the checks read.

**4.2 The orientation is recorded with the machine** (`up` and `x`, decision 2.1), because a verdict holds only in an orientation. A printed part's overhangs and a milled part's sides depend on which way is up.

**4.3 How the agent proposes, and how the user confirms.**

Options:

- **(i) A `confirmed` field.** The agent writes `make` with `"confirmed": false`, a proposal. The user confirms in the app (*Confirm*, which sets it `true`), or tells the agent, which then sets it. `check` doesn't warn of a proposal. The read and the app show it as proposed, and git shows each change of it.
- **(ii) No field.** Every write is the label, and the user's review is the diff and the app's mark on features another program changed (M5's outside tone).
- **(iii) Proposals only in the read.** The core proposes, and only the user writes `make`.

**Recommended: (i).** Trevin's idea has the agent label the part. (iii) takes that away. (ii) leaves a proposal and a decision looking alike in the file.

The API can set `confirmed` like any field: every client is equal (invariant 3). The MCP instructions ask the agent to set it only on the user's word. That's the same trust as `commit`, which an agent can also run.

**4.4 The core never chooses.** The read lists the machines that can make a body, in the shop's order (the user's order of preference), and the orientations each can make it in. The agent proposes from that list. The core proposes nothing: a rule choosing between machines (cheapest, fastest, nearest) would be a heuristic with no input to be exact about.

### Decision 5. The command API, MCP, and the app

Options:

- **(a) Three new commands, and `make` as a field:**
  - `shop`, a read of the project's machines;
  - `shop_write`, the whole machine list written through its gate, guarded by the digest last read;
  - `manufacturability`, a read of each body against each machine;
  - `make`, set by `set_field` and `add_feature`.

  Each is a tool over MCP. The app gets a machine dialog and a body's *Make* section, prototyped first.
- **(b) Typed machine edits** (`machine_add`, `machine_set`, `machine_remove`) instead of `shop_write`. That's three more tools in every agent's context (docs/mcp.md's *Size*: 47 tools, about 110 KB), for a list of a few machines that's cheap to write whole.
- **(c) An `assign_machine` command** instead of a field. That's another tool, and the record would sit outside the feature edits `undo`, `diff`, and the reload banner already cover.

**Recommended: (a).** Section 5 gives the requests, results, and errors, section 6 the MCP tools, and section 7 the app's outline.

### Decision 6. Where it goes, and its steps

Options:

- **(a) A milestone of its own, after M6 closes, before the features M6's open decision 1 moves out of M6** (draft, sweep, loft, helix). Its first slice needs nothing they bring. MK.1 frees a seam the app has today. MK.4's normal box is the analysis the draft feature will want anyway, so draft's port note can study it beside FreeCAD's draft.
- **(b) After the rest of stage 1's features.**
- **(c) Its first steps (MK.1 to MK.3) beside M6's last steps, now.** They'd conflict with M6's PRs in `tools.json`, `warning-codes.txt`, and the schema, which M6 is changing step by step.

**Recommended: (a).** It's ten PRs (section 8), smaller than M6. Its number (M7, with the features after it, or M8) follows how the maintainer settles M6's open decision 1. Until then its steps are named MK.N.

## 3. The shop file

`silico-shop.json`: strict JSON, read by Silico's own reader with a document's rules for numbers (lengths and angles exact, no NaN, no `-0`; ARCHITECTURE.md, *Numbers in the file*). It's written in canonical form (keys in schema order, one leaf entity per line, LF, a trailing newline), so `silico fmt` formats it and git diffs it line by line.

```json
{
  "silico_shop": 1,
  "units": {"length": "mm", "resolution": "1nm"},
  "machines": [
    {
      "id": "fd000001",
      "name": "Prusa MK4",
      "process": "fdm",
      "build_volume": [250, 210, 220],
      "max_overhang": 45,
      "supports": true,
      "note": "0.4 mm nozzle"
    },
    {
      "id": "ml000001",
      "name": "Shapeoko 4",
      "process": "mill_3axis",
      "travel": [400, 400, 75],
      "sides": "top_and_bottom",
      "tools": [
        {"diameter": 3.175, "reach": 12, "end": "flat"},
        {"diameter": 6, "reach": 20, "end": "flat"}
      ]
    },
    {
      "id": "lc000001",
      "name": "Laser",
      "process": "laser",
      "bed": [600, 400],
      "thicknesses": [3, 6]
    }
  ]
}
```

**Fields.** Every field a process has is required and written; only `note` is optional (D6).

| Field | Processes | Rule |
|---|---|---|
| `silico_shop` | | `1` |
| `units` | | As a document's: version 1 takes only millimetres at 1 nm |
| `machines` | | 0 to 64 machines, in the user's order, which is their order of preference (decision 4.4). Never sorted |
| `id` | all | 8 lowercase Crockford base32 characters, unique in the shop, as a feature's |
| `name` | all | A string, 1 to 200 characters. Not unique |
| `process` | all | `fdm`, `sla`, `mill_3axis`, `laser`, or `waterjet` |
| `build_volume` | `fdm`, `sla` | Three `Length`s, each above 0 and at most a kilometre: the machine's X, Y, Z |
| `max_overhang` | `fdm`, `sla` | An `Angle` from 0 to 90: the steepest a downward face may lean from vertical without support, as SolidWorks Print3D's "angle from vertical" |
| `supports` | `fdm`, `sla` | `true` if the user prints supports. Then an overhang is advice (`needs_support`); `false` makes it a limit (`overhang`) |
| `travel` | `mill_3axis` | Three `Length`s, as `build_volume` |
| `sides` | `mill_3axis` | `top` (one setup, the tool from +up) or `top_and_bottom` (a second setup with the part flipped about the machine's X, the tool from −up) |
| `tools` | `mill_3axis` | 1 to 64 tools, each `diameter` (a `Length` above 0), `reach` (a `Length` above 0: its usable length below the holder), and `end` (`flat` or `ball`). In the user's order |
| `bed` | `laser`, `waterjet` | Two `Length`s, the machine's X and Y |
| `thicknesses` | `laser`, `waterjet` | 1 to 64 `Length`s above 0, none repeated, read in any order and written ascending (D5): the sheets the user stocks |
| `note` | all | As a feature's note |

**The gate** refuses each problem at its path, as the document's gate does (`machines.ml000001.tools.1.diameter`), each problem's `feature` `null`. A shop with problems isn't used: checks don't run against it, and `check` warns `shop_invalid` (section 5.4).

**Limits.** These join M4.1 §6's table: a shop's text at most 1 MiB, 64 machines, 64 tools or thicknesses a machine. Past any of them is `invalid_input`, naming the field.

## 4. The checks

Each rule reads the published model's kept data (the body's tight box and each element's description) and the shop. It asks no worker, so a read of one revision against one shop's bytes gives the same answer every time.

### 4.1 Orientations

An orientation is `{"up": U, "x": X}`, where `U` is one of `+x`, `-x`, `+y`, `-y`, `+z`, `-z` and `X` one of those perpendicular to `U`. The machine's +Z is the body's `U`, its +X the body's `X`, and its +Y is Z × X. The 24 are always taken in one order:

- `up` in the order `+z`, `-z`, `+x`, `-x`, `+y`, `-y`;
- within each, `x` in the order `+x`, `+y`, `+z`, `-x`, `-y`, `-z`, leaving out the two parallel to `up`.

The first, `{"up": "+z", "x": "+x"}`, is **as modelled**.

### 4.2 Rules

Each rule is given for a body in one orientation, with u the machine's +Z as a body direction.

- **`too_big`** (a limit; `fdm`, `sla`, `mill_3axis`). The box's sizes along the machine's X, Y, and Z (from the fingerprint's `bbox`, in nanometres) are each compared with `build_volume` or `travel`, in nanometres. Each must be at most the machine's. Exact: integers.
- **`overhang`** (a limit) or **`needs_support`** (advice) (`fdm`, `sla`). A face with an outside whose outward normal n has n·u < 0 leans from vertical by φ = asin(−n·u). It's flagged when φ > `max_overhang` + 1e-12 rad. A face whose normal is −u within 1e-12 rad and whose plane lies at the box's lowest point along u, within 1e-7 mm, is on the bed and isn't flagged. A face's n·u is known exactly:
  - on a plane (its normal);
  - on a cylinder whose axis is parallel to u (zero);
  - on a cone whose axis is parallel to u (constant, MK.3's normal at a point).

  Any other face is `not_checked` until MK.4. The flag's elements are the faces. Its cause gives the steepest φ, to a nanodegree.
- **`undercut`** (a limit; `mill_3axis`). The cutting directions are d = u for `top`, and also −u for `top_and_bottom`. A face is reachable from d when n·d ≥ −1e-12 everywhere on it (a vertical wall is cut by the tool's side). It's flagged when no cutting direction reaches it. A face's n·d is known as for overhangs, and any other face is `not_checked` until MK.4. Faces reachable by normal but shadowed by material aren't judged until the visibility read (section 9). The flag says so in its cause, so a pass claims only what's checked.
- **`inside_radius_too_small`** (a limit; `mill_3axis`). A concave cylinder whose axis is parallel to a cutting direction (within 1e-12 rad), of radius r, needs a tool whose radius is at most r. It's flagged when the smallest tool's radius exceeds r. Concave means the face's outward normal points toward its axis, read from MK.3's normal at a point: (p − a(p))·n < 0, where a(p) is p's foot on the axis. Holes are concave cylinders, and drills are tools, so a hole smaller than every tool is flagged too.
- **`not_flat`** (a limit), and **`thickness_not_stocked`** (a limit) (`laser`, `waterjet`). The sheet's normal is u.
  - Every face must be one of:
    - a plane whose normal is ±u, lying in the box's lowest or highest plane along u, within 1e-7 mm;
    - a plane whose normal is perpendicular to u;
    - a cylinder whose axis is parallel to u (a straight cut side).
  - Any other plane is `not_flat`, naming it: a step, a pocket, a slope. So is a cone, a sphere, a torus, or a cylinder whose axis isn't parallel to u: a face of one of these with any area has normals off the plane perpendicular to u, which no 2D cut makes. Any other face (an extrusion, a B-spline) is `not_checked`.
  - The thickness is the box's size along u, which must equal one of `thicknesses`, exactly in nanometres. Otherwise `thickness_not_stocked` names the top and bottom faces, with the thickness and the nearest stocked sheets in its cause.
- **`too_big` on the bed** (`laser`, `waterjet`). The box's sizes along the machine's X and Y are at most `bed`'s.
- **`not_checked`** (neither limit nor advice). Each element a rule couldn't judge, with the rule in its message.

**MK.4 adds:**

- **`sharp_inside_corner`** (a limit; `mill_3axis`): a straight edge whose two faces OCCT types as concave, parallel to a cutting direction. No end mill leaves a sharp inside corner.
- **`beyond_reach`** (a limit; `mill_3axis`): a concave cylinder parallel to a cutting direction d, of radius r. Its depth is the box's highest point along d less the face's lowest, from MK.4's face box. It's flagged when no tool of radius at most r has a `reach` at least that depth.
- **Each face's normal box.** It takes the curved faces out of `not_checked` wherever OCCT's extremes are exact (decision 2.2). An `end: ball` tool then judges a concave face that isn't parallel to a cutting direction: its least concave radius is compared with the ball's.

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

Each is on the wire as exact JSON in M4.1's envelope, and is strict (M4.1 §2). Errors are only those every read or edit has, unless listed.

### 5.1 `shop` (MK.2)

A read of the session's shop, found as decision 1.1 says. It reads the file on disk each time (a small read, on the core's thread, never the UI's).

Request:

```json
{"session": "s1"}
```

Result:

```json
{
  "path": "silico-shop.json",
  "digest": "5d41402abc4b2a76b9719d911017c592ae8f8e1b5a7c3d2e9f0a1b2c3d4e5f60",
  "machines": [
    {"id": "fd000001", "name": "Prusa MK4", "process": "fdm", "build_volume": [250, 210, 220], "max_overhang": 45, "supports": true, "note": "0.4 mm nozzle"}
  ],
  "problems": [],
  "problems_total": 0
}
```

- `path` is relative to the workspace, or absolute outside one (the app, the CLI). It's `null` where no shop is found, with `digest` `null` and `machines` `[]`.
- `digest` is the SHA-256 of the file's bytes.
- A shop the gate refuses still answers, with its machines as read where they read, and every problem in `problems`. Its `machines` are `[]` if it isn't JSON.

### 5.2 `shop_write` (MK.2)

The whole machine list, checked by the shop's gate and written in canonical form. It's a file of its own, so it's outside the session's transaction and undo stack: it writes at once, inside a transaction or out. The app's dialog has its own OK and Cancel.

Request:

```json
{"session": "s1", "digest": "5d41402abc4b2a76b9719d911017c592ae8f8e1b5a7c3d2e9f0a1b2c3d4e5f60", "machines": [ ... ]}
```

- `digest` is the one `shop` gave, or `null` to create a shop where none is found.
- A new shop is written as `silico-shop.json` in the document's directory.

Result:

```json
{"path": "silico-shop.json", "digest": "9f2c…", "written": true}
```

`written` is `false` where the canonical text is byte for byte the file's already.

Errors:

- `conflict`: the file's digest isn't `digest` (someone changed it since it was read), or `digest` is `null` and a shop exists. Its suggestion is to read `shop` again.
- `invalid_input`:
  - at each field's path;
  - `session` for an untitled session ("save the part first: a shop is found from its file's directory");
  - `digest` where the shop found is outside the server's workspace ("it can be read, but not written, from this workspace").

It's written as a document is, safely (`file`: a temporary file renamed over it), and the disk watch's own-write rule holds for it.

### 5.3 `manufacturability` (MK.3)

A read of the model named. Like the other reads, `model` is `current` or `published` (M4.1 §2).

Request:

```json
{"session": "s1", "model": "current", "feature": null, "machines": null, "orientation": null}
```

- `feature` is a body, by its last feature or its first, or `null` for every body.
- `machines` is a list of machine IDs, or `null` for all, in the shop's order.
- `orientation` is `{"up": ..., "x": ...}`, or `null` (section 4.3).

Result, for docs/mcp.md's bracket (its box 60 × 40 × 50, its names as that session gives them) against section 3's shop, as MK.3 judges it:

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
          "machine": "fd000001",
          "name": "Prusa MK4",
          "process": "fdm",
          "verdict": "not_checked",
          "orientation": {"up": "+z", "x": "+x"},
          "orientations": [],
          "flags": [
            {"code": "not_checked", "message": "3 faces' overhang can't be judged yet: their normals vary across them, and only a plane's, or a cylinder's or cone's about the up axis, are known", "feature": "f0000001", "elements": ["f0000001.fillet.Face(G p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000004))", "h0000002.pocket.Face(G s0000003.sketch.Edge.cb000001)", "h0000002.pocket.Face(G s0000003.sketch.Edge.cb000002)"], "elements_total": 3, "parameter": "machines.fd000001.max_overhang", "cause": "a cylinder about y, and two about x, with +z up", "suggestion": "read the verdict as unknown, never as makeable; MK.4's normal box judges these", "candidates": [], "ranking": [], "advice": null}
          ],
          "flags_total": 1
        },
        {
          "machine": "ml000001",
          "name": "Shapeoko 4",
          "process": "mill_3axis",
          "verdict": "not_checked",
          "orientation": {"up": "+z", "x": "+x"},
          "orientations": [],
          "flags": [
            {"code": "not_checked", "message": "3 faces' reach from the top and bottom can't be judged yet: their normals vary across them, and only a plane's, or a cylinder's or cone's about the up axis, are known", "feature": "f0000001", "elements": ["f0000001.fillet.Face(G p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000004))", "h0000002.pocket.Face(G s0000003.sketch.Edge.cb000001)", "h0000002.pocket.Face(G s0000003.sketch.Edge.cb000002)"], "elements_total": 3, "parameter": "machines.ml000001.sides", "cause": "a cylinder about y, and two about x, with +z up", "suggestion": "read the verdict as unknown, never as makeable; MK.4's normal box judges these", "candidates": [], "ranking": [], "advice": null}
          ],
          "flags_total": 1
        },
        {
          "machine": "lc000001",
          "name": "Laser",
          "process": "laser",
          "verdict": "not_makeable",
          "orientation": {"up": "+z", "x": "+x"},
          "orientations": [],
          "flags": [
            {"code": "not_flat", "message": "4 faces aren't a flat part's with +z up: a cut makes only faces across the sheet and the sheet's own two", "feature": "f0000001", "elements": ["f0000001.fillet.Face(G p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000004))", "h0000002.pocket.Face(G s0000003.sketch.Edge.cb000001)", "h0000002.pocket.Face(G s0000003.sketch.Edge.cb000002)", "p0000001.pad.Face(G s0000001.sketch.Edge.na000003)"], "elements_total": 4, "parameter": "machines.lc000001", "cause": "a plane facing +z at z = 5, between the part's bottom at 0 and its top at 50; a cylinder about y; two cylinders about x", "suggestion": "make the part one thickness, its holes and sides straight through it, or make it on another machine", "candidates": [], "ranking": [], "advice": null},
            {"code": "thickness_not_stocked", "message": "the part is 50 thick with +z up, and the Laser's sheets are 3 and 6", "feature": "f0000001", "elements": ["p0000001.pad.Face(G s0000001.sketch.Edge.na000001)", "p0000001.pad.Face(G s0000001.sketch.Edge.na000005)"], "elements_total": 2, "parameter": "machines.lc000001.thicknesses", "cause": "50 is past the thickest sheet, 6", "suggestion": "make the part a stocked thickness, or add the sheet to the machine", "candidates": [], "ranking": [], "advice": null}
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
- `orientation` is the orientation whose flags are shown.
- `makeable_on` lists the machines whose verdict is `makeable`, in the shop's order.
- Each machine's `flags` are the first 100 of that orientation's, in rule order (section 4.2's), then by element name, with the total.
- `shop` is `null` where none is found: `bodies` are listed with `machines` `[]`.

A box too big, against a printer of 50 × 50 × 50 (`mn000001`, "Mini"):

```json
{"code": "too_big", "message": "the body's box, 60 × 40 × 50, doesn't fit Mini's build volume, 50 × 50 × 50, with +z up and +x along its x", "feature": "f0000001", "elements": [], "elements_total": 0, "parameter": "machines.mn000001.build_volume", "cause": "it fits in none of the 24 square orientations: its longest side, 60, is longer than the build volume's longest, 50", "suggestion": "make it smaller, split it, or make it on a larger machine", "candidates": [], "ranking": [], "advice": null}
```

Errors:

- `invalid_input` names `feature` (not a body), `machines` (an ID the shop doesn't have, with the shop's IDs as candidates), or `orientation` (an `x` parallel to `up`).
- A shop with problems refuses the read as `invalid_input` naming `shop`. Its problems are `shop`'s to list, and its suggestion says to read them.

### 5.4 `make`, and `check`'s warnings (MK.5)

**The field.** It's written on a feature that starts a chain (no `base`), after `suppressed` and before `note`:

```json
"make": {"machine": "fd000001", "up": "+z", "x": "+x", "confirmed": false}
```

The gate checks its shape only: an ID's form, `up` and `x` from section 4.1, and `x` perpendicular to `up`. It never checks the shop, which is another file. A `make` on a feature with a `base` is refused, naming `make` ("only a body's first feature records its machine; this body's is p0000001").

The field is set as `note` is:

```json
{"session": "s1", "revision": 12, "feature": "p0000001", "field": "make", "value": {"machine": "fd000001", "up": "+z", "x": "+x", "confirmed": false}}
```

`"field": "make.confirmed", "value": true` confirms it, and `"value": null` removes it. It reaches no feature, so its commit writes no fingerprint. The outline adds a line under the feature:

```
make: fd000001, +z up, +x along x, proposed
```

The last word is `confirmed` once it's confirmed. The outline is the document's alone, so it names the machine by ID. The read gives its name.

**`check`'s warnings**, appended to `warning-codes.txt` in this order. Each is in the timeline's order, as warnings are (M4.1 §2):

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
- **`make_not_a_body`**: a `make` whose chain doesn't end in a body, because a boolean consumes it as its tool. Its parameter is `make`. Its suggestion: "record the machine on the first feature of the body it's part of, and remove this one".
- **`shop_invalid`**: a shop is found and its gate refuses it, so no machine is checked. Its parameter is `null`, its cause the first problem, and its suggestion to read `shop`.

`not_checked` never warns. `check` claims nothing about a part it couldn't judge, and the read says what wasn't judged. A proposal (`confirmed: false`) never warns either.

### 5.5 `status` and the disk watch (MK.2)

`status` gains `shop`: `{"path": ..., "digest": ...}` or `null`, updated by the disk watch's comparison as it compares the document's file (M5.4). The app re-reads its *Make* section when the digest changes, as it re-reads a model when one is published.

## 6. Over MCP (MK.6)

**The tools.**

- `shop` and `manufacturability`: read-only (`readOnlyHint` true), answered in their turn like other reads.
- `shop_write`: an edit (`destructiveHint` false, `idempotentHint` true).

`tools/list` gains three tools. `add_feature`'s and `set_field`'s schemas gain `make`. MK.6 records the growth, as M6.5 did.

**The server's `instructions`** gain one line, `MAKE`, after the hole's:

> If the user has machines, the project's shop lists them (`shop`), each with its limits. Check that each part can be made: `manufacturability` lists the machines that can make each body, in the user's order, and what stops the rest, each flag naming the faces at fault. Record the machine you propose on the body's first feature with `set_field` of `make` (`machine`, `up`, `x`, and `confirmed: false`), and set `confirmed: true` only when the user has said so. `check` warns of a body no machine can make.

**docs/mcp.md** gains a workflow row after *Drill holes*:

| Step | Tools |
|---|---|
| Make it | `shop` (the project's `silico-shop.json`: each machine's process and limits) and `shop_write` (the whole list, with the `digest` `shop` gave; it's a file of its own, written at once, outside transactions). `manufacturability` (`feature`, `machines`, `orientation`, each `null` for all): for each body, the machines that can make it (`makeable_on`, in the user's order), each machine's `verdict` (`makeable`, `not_checked`, `not_makeable`), the orientations it can make it in (`up` and `x`, the body's axes that face the machine's +Z and +X), and its flags in one orientation, each naming its faces or edges. `not_checked` means a rule couldn't judge an element (named): never take it as makeable. Record the choice with `set_field` of `make` on the body's first feature, `confirmed: false` until the user agrees. |

## 7. The app (outline, for the prototype)

Prototype first: the pieces below are drawn in docs/design/m5-ui/ for the maintainer's approval (MK.8), then ported (MK.9). There's no Manufacture workspace, since Silico has no CAM. Fusion morphs its whole UI per workspace, and Silico adds a section and a dialog instead.

- **Machines dialog** (*Make > Machines…*, and the command search), laid out as Fusion's Machine Library (fusion.md, *Machines and manufacture*):
  - a left pane of places: *This project* (the shop file, its path shown), and later *My machines* (section 9);
  - a list of machines, in the shop's order, reordered by drag (the order is the preference);
  - a details pane of the selected machine's fields for its process.

  OK writes it with `shop_write`, and Cancel leaves it. A conflict shows the shop's new text and offers to reload.
- **A body's *Make* section** in the properties pane, when a body is selected or its row in the browser:
  - the recorded machine and orientation, marked *Proposed* until confirmed, with *Confirm* and *Change…*;
  - then each machine's verdict, in the shop's order.

  A flag is a row, as the error card's are. A click selects its elements in the canvas, as *What's Wrong* does.
- **The browser** shows each body's machine after its name: the outside tone while proposed, plain once confirmed, and the error tone with `machine_cannot_make`.
- **The canvas:** with the *Make* section open, the recorded machine's build volume or travel is drawn as a box in the recorded orientation (Fusion's additive Browser toggles *Platform* and *Build Volume*, and Print3D draws "a transparent box"). A selected flag's faces are tinted. SolidWorks Print3D draws what doesn't fit "in red", and Fusion's *Arrange* highlights a component left outside "red on the canvas".
- **No modal checks:** every read runs on the core's threads, and the section shows its last answer while a new one runs (invariant 4).

## 8. Steps

| Step | Needs | Builds | Done when |
|---|---|---|---|
| MK.0 This design | | This document, its decisions taken | The maintainer approves it, vetoing or taking each decision |
| MK.1 The box in `mass_properties` | MK.0 | **#602's item:** `mass_properties`' `bodies` gain `box`, the fingerprint's tight box (`[Length; 6]`, as `bbox` writes it). The app's document *Size* reads it, and its `SEAM` goes. **Protected:** `commands/mass_properties.json`, its example, and `tools.json` | **By hand:** the bracket's box is `[0, 0, 0, 60, 40, 50]`, and a 10 mm cube's at (5, 5, 5) is `[5, 5, 5, 15, 15, 15]`. **The app:** *Size* shows with the viewport's read refused (the seam's case: an eye inside a solid) |
| MK.2 The shop | MK.0 | **The file:** `silico-shop.json`, read strictly, written canonically, checked by its gate (section 3). Found as decision 1.1 says, the workspace confining writes. **The commands:** `shop` and `shop_write` (sections 5.1, 5.2), and `status.shop` (5.5). **The CLI:** `silico fmt` and `silico check` take a shop file as they take a document. **Protected:** a new `shop-schema.json`; `commands/shop.json`, `commands/shop_write.json`, and their examples; `commands/status.json`; `version`'s limits | **Round trip:** section 3's example is read and written back byte for byte, and `thicknesses` `[6, 3]` is written `[3, 6]`. **The gate:** a `diameter` of 0, a repeated ID, a 65th machine, and `max_overhang` 91 are each refused at their path. **The lookup:** a shop in the repository's root is found from a document two directories down; one beside the document wins; a `.git` boundary stops the walk. **A server** reads a shop above its workspace and refuses to write it. **Conflict:** a write with a stale digest is refused, and the file is unchanged |
| MK.3 The exact checks, and the read | MK.1, MK.2 | **`describe`** gains each face's outward normal at one point of its surface (as M6.3 added its orientation; the cache's describe entries are keyed anew). **The rules** of section 4.2 that are exact today: `too_big`, `overhang` and `needs_support`, `undercut`, `inside_radius_too_small`, `not_flat`, `thickness_not_stocked`, `not_checked`. **The read**, `manufacturability` (section 5.3). **Protected:** a new `make-codes.txt`; `commands/manufacturability.json` and its examples | **Hand values:** (1) A block 60 × 40 × 50 (a rectangle padded) on a 50 × 50 × 50 printer is `too_big` in all 24, and on a 45 × 65 × 55 printer it's `makeable` in exactly `{+z, +y}`, `{+z, -y}`, `{-z, +y}`, `{-z, -y}`: only its 40 fits the machine's X, and then its 60 the Y and its 50 the Z. The bracket of section 5.3 gives section 5.3's answer, byte for byte. (2) A T (stem x 15–25, z 0–30; bar x 0–40, z 30–40; padded 20 along y) with +z up flags exactly the bar's two undersides, 300 mm² each, at φ = 90°: `needs_support` with `supports: true`, `overhang` with `false`. With `-z` up it flags nothing. (3) The same T on a mill with `sides: top` is `undercut` on those two faces, and with `top_and_bottom` it isn't. (4) A 60 × 40 × 20 block with a 40 × 20 × 10 pocket whose vertical corners are filleted r 2: with tools of 6 mm only, `inside_radius_too_small` names the four fillet faces; with a 3.175 mm tool added (r 1.5875 ≤ 2), it passes. (5) A 120 × 80 × 3 plate with four holes is `makeable` on the laser with `±z` up, and `not_makeable` with `±x` or `±y` up (`not_flat`, its holes' walls; `thickness_not_stocked`, 120 and 80). At 4 mm thick it's `thickness_not_stocked`, naming its top and bottom faces. A second 3 mm pad on part of it is `not_flat`, naming the step's face. (6) A 45° chamfer under `max_overhang` 45 passes. **Determinism:** every read twice, byte for byte, on both platforms |
| MK.4 Kernel reads for curved faces and corners | MK.3; a port note, `docs/ports/manufacturability.md` | **`describe`** gains each face's tight box, each face's normal box (the least and greatest of each outward normal component over the face: exact for planes, cylinders, cones, spheres, and tori bounded by lines and circles, and otherwise reported as not exact, which the rules read as `not_checked`), and each edge's two faces with OCCT's concave, convex, or tangent type. Raw facts, the judgments the core's (invariant 2). **The rules:** `sharp_inside_corner`, `beyond_reach`, ball tools, and curved faces in `overhang`, `undercut`, and `not_flat` | **Hand values:** a horizontal hole r 3 through a block, +z up, has φ = 90° at its top; a vertical one none. The bracket's inside fillet (a quarter cylinder r 5, axis y), +z up, is reachable from +z and needs a ball of r ≤ 5. The pocket of MK.3 (4) without fillets flags its four vertical edges `sharp_inside_corner`. A blind hole r 3, 30 deep from the top, on a mill with `sides: top` and one 6 mm tool reaching 20, is `beyond_reach`. **Cost:** `describe`'s time on the golden corpus, before and after, recorded. If it grows past 10%, the reads move to a lazy request cached beside it, with the maintainer's OK |
| MK.5 The record, and `check`'s warnings | MK.3 | **`make`** in the document (section 5.4): read, written, its gate, set by `set_field` and `add_feature`, and its outline line. **The five warnings.** **Protected:** `document-schema.json` (`make` on features with no `base`); `warning-codes.txt` (five codes appended); `commands/add_feature.json`, `set_field.json`, `remove_feature.json` (the feature schema they snapshot); `check.json`'s generated code enum; the warnings' examples | **Round trip:** a document with `make` reads and writes back byte for byte. A `make` on a pocket is refused naming `make`. **Warnings:** the bracket in a shop of only the Mini warns `no_machine_can_make`. Recorded to the Mini, it warns `machine_cannot_make`, not `no_machine_can_make`. Recorded to an ID the shop lacks, `machine_not_in_shop`. On a box consumed as a cut's tool, `make_not_a_body`. With a shop whose JSON is cut short, `shop_invalid` and nothing else of these. **No reach:** setting `make` writes no fingerprint and runs no rebuild (the fake kernel's call record is empty) |
| MK.6 Over MCP | MK.4, MK.5 | Section 6's tools, `MAKE` line, and docs/mcp.md row. **The done test** (`crates/silico-cli/tests/make.rs`), a recorded session: given a shop of a printer and a laser, an agent designs the bracket and a 3 mm plate, reads `manufacturability`, records each body's machine with `confirmed: false`, and `check` is clean. With the plate's pad changed to 4 mm, `check` warns `machine_cannot_make`. **Protected:** `tools.json` | The session replays byte for byte. Its verdicts match MK.3's hand values |
| MK.7 The corpus | MK.4 | The rules run on the NIST corpus (`pixi run corpus`), each verdict recorded, as a sweep against crashes and hangs. No FreeCAD oracle exists for these rules (FreeCAD 1.1.3 has none). Expected values stay by hand | No rule panics, hangs, or exceeds its time on any corpus part, and two runs agree byte for byte |
| MK.8 The app's prototype | MK.5 | Section 7 drawn in docs/design/m5-ui/: the Machines dialog, the *Make* section, the browser's labels, and the volume box | The maintainer approves it |
| MK.9 The app | MK.8, MK.6 | The prototype ported: the dialog through `shop_write`, the section through `manufacturability`, *Confirm* through `set_field` | **Through `egui_kittest`:** the dialog's OK writes exactly what the typed `shop_write` would, byte for byte. *Confirm* writes `make.confirmed` true and nothing else. A flag's row selects its faces. An agent's `shop_write` updates an open dialog's list through `status.shop`, without a frame waiting |

## 9. Later, and not in this design

Each is additive: a field, a rule, or a read that renames nothing and fails no document that works today.

- **The user's library** (decision 1(c)): machines kept per user, outside any repository (as Fusion's *My Machines* and FreeCAD main's asset directory), offered by the Machines dialog and an agent's `shop` as a list to copy into the project's shop. Checks still read only the project's file.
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
3. **New `commands/shop.json` and `commands/shop_write.json`**, with examples (MK.2). **`commands/status.json`** gains `shop` (MK.2). **`commands/version.json`**'s example gains the shop's three limits (MK.2).
4. **New `make-codes.txt`** (MK.3): `too_big`, `overhang`, `needs_support`, `undercut`, `inside_radius_too_small`, `not_flat`, `thickness_not_stocked`, `not_checked`, then `sharp_inside_corner` and `beyond_reach` appended in MK.4.
5. **New `commands/manufacturability.json`** and its examples (MK.3).
6. **`document-schema.json`** (MK.5): an optional `make` on each feature type that can start a chain, and a `Make` definition (`machine`, `up`, `x`, `confirmed`). Every document valid today stays valid.
7. **`warning-codes.txt`** (MK.5): `no_machine_can_make`, `machine_cannot_make`, `machine_not_in_shop`, `make_not_a_body`, `shop_invalid`, appended. With it, `commands/check.json`'s generated enum and five new examples in `commands/examples/warning/`.
8. **`commands/add_feature.json`, `set_field.json`, `remove_feature.json`** (MK.5): the feature schema they snapshot gains `make`.
9. **`crates/silico-mcp/tests/contract/tools.json`** (MK.1, MK.5, MK.6): the three tools, `mass_properties`' output schema, `add_feature`'s and `set_field`'s schemas, and `check`'s output schema by the five codes.
10. **`describe`'s cache entries** (MK.3, MK.4) are keyed anew as the description grows, as M6.3's orientation was. No protected file holds them.

No error code is added: `conflict` and `invalid_input` cover the refusals.

**Not protected, but changed by the steps:** ARCHITECTURE.md's *Document model* gains a line on `make` and the shop file (MK.5). docs/cli.md gains the shop file (MK.2). docs/mcp.md gains section 6's row (MK.6). CLAUDE.md's status, as each step lands.

## 11. Determinism

M4.1 §10 holds, and:

- **Inputs:** a read's answer is a function of the published model (its revision) and the shop's bytes (its `digest`, given in the answer). Nothing reads the clock, a `HashMap`'s order, or the machine it runs on.
- **Numbers:** box fits compare integers in nanometres. Angles and directions are compared in `f64` with OCCT's fixed tolerances, through `libm` (asin), never the platform's math.
- **Orders:**
  - machines in the shop's order;
  - orientations in section 4.1's order;
  - flags in section 4.2's rule order, then by element name;
  - warnings as M4.1's are.
- **The kernel's additions** (MK.3, MK.4) are raw facts from the deterministic recipe's worker, checked by `cross_platform_determinism` like every description.

## 12. For the maintainer

Each decision with its recommendation, for a veto or a nod:

1. **The machine list:** a committed `silico-shop.json` per project, found in the nearest ancestor up to the repository's root; a per-user library later, to copy from (1(b), 1.1(i)).
2. **The machine model:**
   - the 24 square orientations;
   - five processes (`fdm`, `sla`, `mill_3axis`, `laser`, `waterjet`), each limit a field only once a step checks it;
   - box fits, planar overhangs and undercuts, inside radii, and flat parts now, exact;
   - curved faces, sharp corners, and reach after a new `describe` read;
   - wall thickness and shadowing later (2.1(a), 2.2).
3. **Flags:** a `manufacturability` read with every flag, and five `check` warnings for the verdicts that matter. `not_checked` is never taken as makeable (3(b)).
4. **The record:** `make` on the body's first feature (machine, `up`, `x`, `confirmed`). The agent proposes with `confirmed: false`, and the user confirms. The core never chooses (4.1(a), 4.3(i)).
5. **The API:** `shop`, `shop_write`, and `manufacturability`, with `make` set as any field, and three MCP tools. The app gets a Machines dialog and a body's *Make* section, prototyped first (5(a)).
6. **Placement:** a milestone of its own after M6, ten steps, MK.0 to MK.9 (6(a)).

Protected files the steps would change are listed in section 10; none changes here.
