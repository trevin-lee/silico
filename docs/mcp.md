# Silico over MCP

`silico serve` is Silico's MCP server. An agent connected to it opens `.silico` documents, edits their features, reads the model's elements and measures, renders the part, and exports it, with each command one tool. This guide covers connecting an agent and the workflow it follows. The shapes are in [design/m4.1-command-api.md](design/m4.1-command-api.md) (every command's request, result, and errors) and [design/m4.9-mcp.md](design/m4.9-mcp.md) (the server: protocol, exact JSON, cancellation, progress); the CLI's `serve` is in [cli.md](cli.md).

## Setup

**Build.** From the repository:

```bash
pixi run build      # OCCT first if its inputs changed, then the workspace
```

This puts `silico` and its workers (`silico-kernel-worker`, `silico-sketch-worker`, `silico-render-worker`, `silico-step-worker`) in `target/debug/`. `silico` looks for each worker beside its own executable, following any links to it, not in the working directory or on `PATH`. So the client can run `target/debug/silico` or a symlink to it. A copy elsewhere finds no workers until each is beside it or named by `SILICO_KERNEL_WORKER`, `SILICO_SKETCH_WORKER`, `SILICO_RENDER_WORKER`, or `SILICO_STEP_WORKER`.

`silico serve` checks its four workers (kernel, sketch, render, STEP) when it starts, and starts with all of them or not at all. If any is missing it doesn't start: it exits 2 before the handshake, and stderr names each worker missing, the directory it looked in, and the worker it looked for.

**Connect Claude Code.** One server per client, started by the client over stdio:

```bash
claude mcp add silico -- /path/to/silico/target/debug/silico serve --workspace /path/to/models
```

This adds it for the directory you run it in. For every project use `claude mcp add --scope user silico -- …`; to share it through the project's `.mcp.json`, use `--scope project`. Options go before the name, never after `--`. Set the server's environment the same way, with another option between `--env` and the name: `claude mcp add --env SILICO_LOG=debug --scope user silico -- …`. Run `/mcp` in Claude Code to see that it connected. Any other MCP client takes the same command in its config, with `"env": {...}` beside `args` for its environment:

```json
{
  "mcpServers": {
    "silico": {
      "command": "/path/to/silico/target/debug/silico",
      "args": ["serve", "--workspace", "/path/to/models"]
    }
  }
}
```

**The workspace** is the directory the documents are in: `--workspace DIR`, or the directory the client starts the server in if it's left out. Give it, since clients differ in where they start servers. Every path a tool takes (`open`'s, `render`'s `to`, `export`'s) is relative to it, and one leading out of it, by `..` or through a link, is refused. The directory must exist: a workspace that can't be reached, or the root of a disk, stops the server at startup (exit 2), with the reason on stderr.

**Where things live:**

- **Sessions** are in the server's memory: `s1`, `s2`, ... in the order `open` made them, at most 16 open at once. They end with the server. A committed edit is in the file; an open transaction is rolled back and its edits are lost. An untitled session (`open` with `path: null`, `create: true`) has nothing on disk until its first `commit` with a path: one left unsaved leaves nothing behind.
- **Documents** are the `.silico` files in the workspace, written only by `open` with `create` and a path, by `commit`, by `format`, or by an edit made outside a transaction.
- **The rebuild cache** is `.silico-cache/` beside each document (none for an untitled session until its first save), ignoring itself in git, its entries sealed with a secret of yours at `~/.cache/silico/cache-secret` (or `$XDG_CACHE_HOME/silico/cache-secret`). `cache_clear` empties it.
- **Logs** go to stderr, where the client keeps its MCP servers' logs: `warn` and above, unless `SILICO_LOG` (a `tracing` filter, set in the client's config) says otherwise. Stdout holds only MCP's messages. Each session also keeps its own recent events for `read_logs`.

`tools/list` gives 49 tools, each tool's `inputSchema` its request and `outputSchema` its whole answer. Its input schemas are about 110 KB of an agent's context (compact), `add_feature`'s about 31 KB of it: M6's three types grew it from 24.7 KB, `linear_pattern` by about 2.1 KB, `polar_pattern` by 1.7 KB, and `mirror` by 0.5 KB, with 1.2 KB the three share (`copies`, an instance, the origin's axes). [docs/design/m4.9-mcp.md](design/m4.9-mcp.md)'s *Size* gives the figures as first measured, at 23 tools.

## The workflow

The server's `instructions`, which every client is given at `initialize`, say how to make a solid, how to repeat or mirror a feature, how to hollow it, how to drill holes in it, how to build on a plane of one's own (a `plane`, by its `method` and `reversed`, sketched on with `plane: {"feature": <its ID>, "reversed": false}`, mirrored about by its ID, and read by `plane`), how to sweep a coil, spring, or thread, how to loft between sketches, and the three rules an agent most needs: build solids from sketches, as a person does in the app (a sketch on a plane or a face, then a pad, pocket, revolve, or groove of it); repeat or mirror what's built with a `linear_pattern`, `polar_pattern`, or `mirror` of it rather than sketching each copy again, its copies' elements named with `C` and their instance (`S` for a whole solid's), and `pattern` saying where each instance lies; edit inside a transaction, read `model: "current"` after an edit, and name an element only as `elements` or `query` gives it; and how to make a part with no file yet.

**Build from sketches.** The maintainer decided on 2026-11-09 that the app makes solids only from sketches, as SolidWorks does ([docs/design/m5.0-app.md](design/m5.0-app.md), section 8, *The toolbar*). The core still reads primitives, so older documents and a feature written as a `box` work as before, but a part an agent builds from sketches is one a person opening it can edit the way they'd have built it. The worked example below builds the bracket that way.

**Every argument is given.** A request is read strictly: each field its shape has must be present, `null` where it allows none (`"feature": null` for every body), and a field it doesn't have is refused. `schema` (`{"of": "query"}`, or `{"of": "document"}` for the document's JSON Schema) gives the same shapes `tools/list` does.

| Step | Tools |
|---|---|
| Open a document, or make one | `open` (`path`, `create`). With `path: null` and `create: true`, an untitled part: nothing on disk, its edits made inside a transaction (one made outside is refused, having no file to save to), and the first `commit` given a `path` saves it there, after which the session holds that file. A document the gate refuses still opens, with its problems in the result, so it can be mended with `replace_text`; the other edits are refused until it is. |
| See what's there | `outline`, `text` (the document now, or, with `revision`, a revision the session holds: after a response that says `reloaded`, the text the reload replaced), `status`, `check`, `timeline` (the features in order, structured: each one's type, name, inputs, and health from the model named, and the bodies), and `diff` (what changed between two revisions the session holds: after a response that says `reloaded`, from the revision you last saw to `null`; or between one and the file on disk, `"disk"`, read when named, inside a transaction too) |
| Find elements by name | `elements` (a page of a solid's faces, edges, and vertices, each with its geometry and measures; `after` for the next page) and `query` (a kind, a surface or curve type, `facing` a direction, ranges of measures, an order, a limit). Use a name exactly as given. A feature that stores names (a fillet's or chamfer's `edges`) takes only stable ones. An element whose `name` is unstable (one that came about for more than one element, a `~n` duplicate, or an element by its number) may have a stable name in `aliases`; use that, and if it has none, no stored reference can name it. `distance`, `angle`, and `render`'s `highlight` take any name. A stored name is found again after upstream edits, or fails as `reference_broken` with candidates, never re-pointed. |
| Edit | `begin`, then `add_feature` (`before` a feature, or `null` for the end), `set_field`, `remove_feature`, `move_feature` (`before` a feature, or `null` for the end), `suppress_feature` (`suppressed` true or false), `replace_text`, `sketch_add`, `sketch_remove`, `sketch_split`, `sketch_trim`, `sketch_unjoin`, `sketch_merge`, `sketch_extend`, or `sketch_join`, each with the `revision` the session's last answer gave. Inserting, moving, and removing rewire the chain of `base` links they change, each change listed in `rewired`: a removed feature's consumer takes its base, and one refused names both features where nothing can stand in. Suppressing a feature rewires nothing: what consumes it builds on the nearest unsuppressed feature up its chain, and its dependents (a feature whose sketch it is, one naming its elements, one left with nothing to build on) go with it, listed in `suppressed`; unsuppressing a feature takes back what it needs, listed in `unsuppressed`. Inside the transaction, `undo` and `redo` step back and forth through its edits, one at a time or `to` a revision (each restored byte for byte at a new revision), and `status`'s `transaction` says whether the document differs from `begin`'s (`changed`) and what's left to undo and redo. Then `commit` to save (`path` `null`, its own file) or `rollback` to undo every edit since `begin`. An edit outside a transaction saves at once. Outside a transaction, a change made to the file by someone else is reloaded before the next command (`"reloaded": true`, a new revision; `diff` from the old revision to `null` says what changed), and an edit at the old revision is refused as `conflict`. Inside one, `commit` is refused as `conflict` if the file changed: `diff` from the transaction's `base` to `"disk"` shows what changed on disk (nothing is reloaded), and from `base` to `null` your own edits, before you roll back or save elsewhere with `path`. A `diff` or `text` naming revisions by number reads nothing of the file. To put the old revision back, read its `text` with that `revision`, then `begin` and `replace_text` it: an edit like any other, which `undo` takes back and `commit` saves over the change. |
| Edit a sketch | `sketch_add`: points, lines, circles, arcs, and constraints, each as the document writes it with a fresh random 8-character ID, never one the sketch holds or a removal freed (a name a feature stores of the removed member would find the new one), checked whole, each problem at its member's path (`circles.cb000003.radius`). `sketch_remove`: members by ID; a curve takes the points no other curve uses and every constraint on what goes, and a point a curve still uses is refused. Neither is refused for what the sketch's solve then finds: a constraint that over-defines it is added, and `check` reports the conflict (make the dimension driven with `set_field`, or remove it). `sketch_split` (a line or an arc at one position on it, a circle at two), `sketch_trim` (the part of a curve between the curves that cut it either side of `pick`), `sketch_unjoin` (one curve off a point it shares), `sketch_merge` (points made one, the first named kept where it is), and `sketch_extend` (a line's or an arc's `start` or `end`, `by` a length, an angle, to a point on its carrier, or to the `next_curve` it meets, which the core finds; nothing holds it there after, so merge the end into a point it lands on), and `sketch_join` (a split's two pieces, named by the point they share, one curve again: the joined curve the one curve in `modified`, the other piece in `removed`, nothing retyped, and a piece's length, midpoint, or equal refused: remove it, or dimension the outer ends) write geometry, so the sketch's solve judges each against the solve before it: one whose solve is worse (a conflict or a redundancy it adds, or no solution) is refused, the sketch as it was, but a conflict the sketch had already isn't the edit's, though a line's end moves only in a sketch whose constraints agree: in one that conflicts `sketch_extend` refuses it `over_constrained`, naming the conflict, as a drag is (for a merge that fails, name first the point the constraints hold). Their `ids` give the new members' IDs, in the order the result's `added` lists them, or `null` for the core's; a replay passes back the `added` it recorded. A split or trim lists in `references` the features whose stored names its curve reached: each now finds only the start-side piece, so read them again (`elements`). A join lists those either piece reached: a name made from the kept piece finds the whole curve again, and one made from the other piece fails (`reference_broken`). |
| Repeat or mirror | `add_feature` of a `linear_pattern` (one or two `directions`, each `along` `x`, `y`, or `z`, the model's axes, or a straight edge or a planar face by name, a face along its outward normal; its `count`, the original included; its `distribution`, an `extent` from the first instance to the last or a `spacing` between neighbours, each a `length`; and `reversed`), a `polar_pattern` (an `axis`, an origin axis or a straight or circular edge; a `distribution`, an `extent` angle, 360 a whole turn, or a `spacing` angle between neighbours, each an `angle`; a `count`; and `reversed`, which turns it left-handed), or a `mirror` (a `plane`: `xy`, `xz`, `yz`, or a planar face). Each has `copies`: `{"type": "features", "features": [...]}`, features in its `base`'s chain, each a `pad`, `pocket`, `revolve`, `groove`, `helix`, `helix_cut`, `sweep`, `sweep_cut`, `hole`, `loft`, or `loft_cut` (a fillet, chamfer, boolean, shell, or draft is refused: copy what it's built from, or the solid), or `{"type": "solid"}`, the whole base. `skip` leaves instances out by index (`[[2], [2, 1]]`, never the original). `pattern` reads each instance's place and state. A copy off the base, a base cut in pieces, and a pattern that changes nothing are refused; a copy that adds or removes nothing is built, with the warning `instances_changed_nothing`, whose `elements` paste into `skip` (past 100 of them, read every one from `pattern`'s `instances`). Name a copy's elements as `elements` or `query` gives them: `C` and its instance for a feature's copy, `S` for a whole solid's; `C2,1` is two steps along direction 1 and one along direction 2, by place in `directions`: reordering them, or dropping the first, moves copies under their names, and `skip` with them (with the first dropped, a `skip` entry of two offsets is refused); read `pattern` after such an edit. |
| Construction planes | `add_feature` of a `plane`, a plane with no solid, by its `method`: `offset` (`from` an origin plane, a planar face by name, or another plane by its ID, moved `distance` along its normal), `angle` (`from` such a plane, turned by `angle` about a `hinge`, an origin axis or a straight edge in or parallel to it), `three_points` (three vertices by name, the normal by the right-hand rule on their order), or `normal_to_edge` (square to a straight or circular `edge` at the proportion `at` of its length); `reversed` flips its normal, not its place. A sketch on it gives `plane` as `{"feature": <its ID>, "x": <axis token>, "reversed": ...}` (`x` left out for its default), and a `mirror`'s `plane` may be its ID. `plane` reads where the rebuild placed it: its `normal` and `offset`, and the frame a sketch on it takes by default (`origin`, `default_x`, `x`, `y`), or `placed` null and why in `plane_problem`. What uses a plane that didn't place is blocked on it. |
| Hollow | `add_feature` of a `shell`: its `base`, the `faces` to open (at least one, each by its name as `elements` or `query` gives it), a `thickness`, a `direction` (`inside` the solid, or `outside` it), and a `join` (`arc`, the wall's corners rounded, or `intersection`, sharp). A face's name that no longer finds a face is `reference_broken` with candidates; a wall OCCT can't offset (thicker than a fillet's radius, past a face's curvature, through the solid's middle) is refused naming the faces it can, and a hang is kept for the session until `check` with `fresh`. |
| Drill holes | Sketch a point where each hole goes: every point of the sketch that isn't construction is a hole (a lone point, a circle's centre, a line's end), and a point that's construction is none. Then `add_feature` of a `hole`: its `base`, its `sketch`, a `diameter`, a `head` (`{"type": "none"}`, a `counterbore` with its `diameter` and `depth`, or a `countersink` with its `diameter` and included `angle`), and an `extent` (`blind`, with its `depth`, a `drill_point`, `{"type": "angle", "angle": 118, "depth_to": "shoulder"}` or `"tip"`, or `{"type": "flat"}`, and `reversed`; or `through_all`, with `reversed`). `hole_sizes` gives ISO 273's clearance and ISO 2306's tap-drill diameters to fill it from. Its faces and edges are named by the role of the profile's curve or point at each hole's point (`h.hole.Face(G wall s.sketch.Vertex.<id>)`, `h.hole.Edge(G rim s.sketch.Vertex.<id>)`). Two points at one place are refused naming both; a hole that cuts its base in two, or whose every hole misses it, is refused; one some of whose holes miss is built, and `check` warns `holes_changed_nothing`, naming their points. |
| Sweep a helix | Sketch the section of a coil, spring, or thread beside an axis in its sketch (`x_axis`, `y_axis`, or a line's ID), every point of it more than 1e-7 off the axis, one region. Then `add_feature` of a `helix` (its `base` optional, which it joins) or a `helix_cut` (its `base` required, which it cuts): its `sketch`, `axis`, an `extent` `{"type": "pitch_height", "pitch": P, "height": H, "reversed": false}`, or, to fix the turns, `{"type": "pitch_turns", "pitch": P, "turns": T, "reversed": false}` or `{"type": "height_turns", "height": H, "turns": T, "reversed": false}` (T to nine decimals, the third value worked out exactly; `reversed` advances against the axis), and a `hand`, `right` or `left` (the right-hand rule about the way it advances). It makes H/P turns, worked out in whole nanometres (or T): at most 100, and a last part turn of at least 0.00001 of one. Refused when it is built: turns that meet (a pitch no more than the section's height along the axis, with a whole turn or more; short of one, the last of the turn within 1e-7 of its start), a pitch more than 100 times the section's distance from the axis, more than 500 section edges or 2000 side faces (edges times turns). Its side faces and the edges its points sweep are named by their turn (`x.helix.Face(G turn2 s.sketch.Edge.<id>)`, `x.helix.Edge(G turn2 s.sketch.Vertex.<id>)`), as are the edges and vertices where one turn meets the next; its start (`M`) and its end (`G`, no turn) are a pad's bottom and top, so a reference to its end follows it when the turns change, and one to a turn that goes is `reference_broken`. A pattern or mirror copies a helix as it copies a pad or pocket. |
| Loft | Sketch each section on its own plane (a `plane` feature `offset` from an origin plane or a face, or at an angle, sketched on by its ID, as above), then `add_feature` of a `loft`: its `sections`, the sketches in order, `ruled` (flat walls from section to section) or not (one smooth surface), and `closed` (ruled, three sections or more: the last joined back to the first). A `loft_cut` has a `base` and cuts the loft from it; a `loft` may have one and fuses with it. Each section is one region with at most one hole, every section as many, or a single point (every curve construction) first or last. The core matches the sections' corners by where they lie, never by how each was drawn, cutting each loop where the others' corners fall. A wall is named by the curves it joins (ruled, the two sections'; smooth, the first and last's), and two walls named alike add the corner or circle vertex their column starts from (`k.loft.Face(G s.sketch.Vertex.<id>, G s.sketch.Edge.<id>, G t.sketch.Edge.<id>)`); side edges by their ends; the end faces `Face(M <first>.sketch.Face1)` and `Face(G <last>.sketch.Face1)`. Sections on one plane, centred alike, doubling back (both neighbours of one beyond its plane), of unlike hole counts, or cut past 10,000 edges in all are refused, naming the section (`sections.N`). |
| Sweep along a path | Sketch the profile (one region) in one sketch and the path in another, before it: the path is its sketch's curves that aren't construction, one chain (no point on three curves, no two pieces), of lines and arcs meeting tangent to 1e-6 rad (round a corner with a sketch fillet), or one circle. Then `add_feature` of a `sweep` (its `base` optional, which it joins) or a `sweep_cut` (its `base` required, which it cuts): its `sketch`, its `path`, and an `orientation`, `follow` (the profile turns with the path: SolidWorks' Follow Path, Fusion's Perpendicular) or `fixed` (it keeps parallel to itself: Keep Normal Constant, Parallel). An open path starts at the end on the profile's plane (if both lie there, the one inside the profile); a closed one crosses that plane once inside the profile. Refused when it is built, each naming its points or curves in the path's sketch (`s.sketch.Vertex.<id>`, `s.sketch.Edge.<id>`): a point three or more curves end at, or curves in two or more pieces (an edit that leaves the path so is taken, and the sweep fails until it's mended), a corner, a path that doesn't start at the profile or lies in its plane where it starts, an arc tighter than the profile's reach toward its centre (`follow`), and a `fixed` path that turns back toward the profile's plane, runs along it, or is closed. Its walls are named by the profile's curve and the path's curve they sweep (`e.sweep.Face(G s1.sketch.Edge.<id>, G s2.sketch.Edge.<id>)`), its rails by the profile's point and the path's curve, and its section edges and vertices at each joint by the path's point, so a reference to one follows edits to the path's other curves; its start (`M`) and its end (`G`) are a pad's bottom and top, so a reference to its end follows the end when a curve is added there. A pattern or mirror copies a sweep as it copies a pad or pocket. |
| Drag a sketch | `drag_begin` a point (`point`), or a curve's edge (`curve`, and `press`, where on it the press landed), the others `null`: one drag a session. `drag_move` the cursor (`to`, in the sketch's coordinates) for each frame: the part's points where PlaneGCS put them (`solved`), or none (`failed`, `invalid`, or `dropped`, a newer move having replaced it). `drag_end` at the final cursor saves the sketch moved there from where the drag began and solved whole, one edit (undoable inside a transaction), or with `to: null` changes nothing. As the geometry edits are, a release whose solve is worse than the sketch's before the drag (a redundancy it adds; a conflict or a failure keeps `kept: begin`) is refused, the sketch as it was; one the sketch had already isn't the drag's. Any edit, undo, or reload ends the drag, and its moves are then refused: begin again. |
| Save as | `commit` with a `path` (relative to the workspace, ending in `.silico`): the transaction's document is written there, even if nothing changed, and the session holds that file from then on, letting its old one go, which is left as it is (a file changed on disk is kept). A file already there is refused unless `"replace": true`; so are the session's own file (give `path` `null`), a file another session holds, a path outside the workspace, and a directory. |
| Size a hole | `hole_sizes` (no session): ISO 273's clearance hole diameters by metric screw size and fit (`fine`, `medium`, `coarse`: SolidWorks' close, normal, and loose; normal is the usual), and ISO 2306's tap drill diameters by metric coarse thread, each table with its standard and the reproduction its rows were checked against. A hole stores only its numbers, so copy the value into its `diameter`. Its head cuts fill a `head`: `counterbore`, DIN 974-1's counterbores for ISO 4762 socket head cap screws (each row's `diameter` and `depth`), and `countersink`, the 90° countersinks for ISO 10642 countersunk socket screws (each row's `diameter`, at the table's `angle`). |
| Read the model | `check`, `elements`, `query`, `mass_properties`, `distance`, `angle`, `render`, `timeline`, `meshes`, `sketch`, `pattern`, `plane`, `draft` each take `model`: `current` waits for the session's latest edit to rebuild; `published` answers at once from the newest model rebuilt, which may be older. The answer's `model.revision` says which it read. |
| Measure | `mass_properties` (volume, area, centre of mass), `distance` and `angle` (between two named elements) |
| Read a sketch | `sketch`: a sketch as the model solved it, its plane in 3D, its state (`under_defined`, `fully_defined`, `over_defined`, `no_solution`, `invalid`) and degrees of freedom, each point, curve, and constraint as the document writes it at its solved values with its own state (a constraint `satisfied`, `conflicting`, `redundant`, `partially_redundant`, or `unsolved`), its profile's regions by curve ID or why it makes none (`profile_problems`), why it wasn't solved (`solve_problem`), and, for a sketch on a face the rebuild couldn't place, `plane` null and why in `plane_problem` (a broken face's candidates among it). |
| Read a draft | `draft` (`draft`, the draft's ID): its `angle` and `reversed` as stored, its `neutral` plane as the rebuild resolved it (a `point` and the unit pull `normal`, or `null` where it can't be resolved), and `faces`, each face it lists or drafts in its base's face order, by its name (the drafted solid's too: a draft renames nothing) and its `state`: `named` (listed and drafted), `tangent` (drafted though not listed: OCCT drafts every face tangent to a listed one, and theirs), `unchanged` (listed, but already at the angle, so OCCT left it), or `null` where the draft didn't build, with its `problems`. A feature that isn't a draft, or is suppressed, is refused. |
| See it | `render`: a named `view` or a `camera`, `width` and `height`, elements to `highlight`, and `to`, a PNG path in the workspace or `null`. The PNG comes back as an image beside the result. |
| Display meshes | `meshes`: what the app's viewport draws, as JSON: a named `view` or a `camera`, `width` and `height`, `features` (`null` for every body), and `held`. Each body at the largest power of two no coarser than half a pixel, from the meshes `render` makes: its `positions`, `normals`, and `triangles`, its `edge_points`, each face and edge by name with its stability, its `key`, and the half pixels its level `serves`. Give back each body's `key` and `deflection` in `held` and a re-read leaves out the geometry of those it holds. A response past 128 MiB is refused, naming `features` for several bodies, or the side that meshes one coarser. To look at the model, `render` is cheaper. |
| Export | `export`: `format` `3mf` with a `tolerance` in mm (FreeCAD's is 0.1), or `step` with `tolerance: null`; `path`; `replace`; `features` (`null` for every body). It reads the current model. |
| Diagnose | `read_logs`: the session's recent events of a `level` and every level more severe, of one `feature` or all, `after` the last read's `next`, at most `limit`. It answers at once, even while a rebuild runs. |
| Long work | A call whose `_meta` has a `progressToken` gets MCP progress notifications while it rebuilds. MCP's `notifications/cancelled`, or the `cancel` tool, stops a call. `status` says what's running. `cancel` with `rebuild` stops the session's rebuild while `status.rebuild.state` is `running`, and the call waiting on it, if one is, answers `cancelled`. |
| Finish | `close`. It's refused while a transaction is open. |

Feature IDs: `add_feature`'s feature may give its `id`, or leave it out, and the core makes one. Sketch members (points, lines, circles, arcs, constraints) always give theirs, unique within the sketch. An ID is 8 lower-case Crockford base32 characters (digits and letters but i, l, o, and u), such as `s0000001` or `pa000001`.

**Keep results small.** Each element entry is about 600 bytes, and each result is sent twice (as `structuredContent` and as text). Claude Code cuts off a tool's result past 25,000 tokens by default (`MAX_MCP_OUTPUT_TOKENS`). So ask `elements` and `query` for small pages (a `limit` of 50 or so), narrow `query` by kind, type, and measures, and read one feature's text with `text`'s `feature`.

## Errors and refusals

Every tool answers with its command's envelope, as `structuredContent` and as the same text in `content`. A command that ran has `ok: true` and its `result`. One that was refused or couldn't run has `ok: false` (and MCP's `isError: true`), with every reason in `errors`, the first 100 listed and `total` counting them all. For example, a second `begin`:

```json
{"ok": false, "session": {"id": "s1", "path": "part.silico", "revision": 1, "transaction": true, "reloaded": false}, "model": null,
 "errors": [{"code": "invalid_input", "message": "a transaction is already open in this session", "feature": null, "elements": [], "elements_total": 0, "parameter": "session", "cause": null, "suggestion": "commit or roll back the open transaction, then begin again", "candidates": [], "ranking": [], "advice": null}],
 "total": 1}
```

Each error says:

- `code`: one of [the codes](../crates/silico-core/tests/contract/error-codes.txt), never renamed, which every tool's output schema lists (`enum`), as `check`'s lists the warnings' codes;
- `message`;
- the `feature` and the `elements` at fault (the first 100, with `elements_total`);
- the request's `parameter` at fault;
- the underlying `cause`;
- a `suggestion` of what to do;
- for a name that finds nothing, `candidates`: the likeliest names now, none of them taken for it;
- `ranking`, why each candidate is where it is, one a candidate: what it's made from that the broken name is (`shared`), what of the broken name it isn't (`unshared`), whether it's the broken name's own feature's (`same_feature`), and, for a name by number that finds nothing, its element numbered nearest and how far (`nearest`); `[]` where candidates follow another rule, which the suggestion states;
- for a kernel fault, `advice`, what its suggestion advises, as data: `change_the_values` (the request's values crashed the worker and would again: edit them, never retry as is), `simplify_or_wait` (it ran past its time: simplify the operation, or try again), `try_again`, or `try_once_more`; `null` for any other error, and a fault whose advice is in its words alone.

```json
{"code": "reference_broken", "message": "elements.1, \"k7f2qx3m.box.Face7\", names no element of the live solids", "feature": null, "elements": ["k7f2qx3m.box.Face7"], "elements_total": 1, "parameter": "elements.1", "cause": null, "suggestion": "name the element as the model now names it: the candidates are the likeliest, none taken for it", "candidates": ["k7f2qx3m.box.Face6"], "ranking": [{"shared": [], "unshared": ["k7f2qx3m.box.Face7"], "same_feature": true, "nearest": {"element": "k7f2qx3m.box.Face6", "gap": 1}}], "advice": null}
```

A document's problems are not a refusal: a `check` that finds a failed fillet has `ok: true`, with the problems and warnings in its result. `worker_crashed`, `worker_timeout`, `worker_unavailable`, `protocol_error`, `resource_exhausted`, and `internal` are kernel faults, not the document's. A rebuild that met one says so once, in `model.fault`, and its revision keeps it, so reading again returns the same fault. Follow the suggestion, which is usually `check` with `fresh: true` to try it again; `advice` says as data whether trying again can help.

A tool that doesn't exist, or arguments that aren't an object, is a JSON-RPC error (`-32602`) rather than a result, its `data` the same refused envelope. An unknown tool's lists the tools as candidates.

**Limits.** `version` returns every limit as data, and [the design's *Limits*](design/m4.1-command-api.md#limits) says what happens past each. Most are refused as `invalid_input`, with the limit in the message. The ones an agent meets first: `elements` and `query` return at most 1,000 entries a call, at most 16 sessions are open at once, and a kernel request times out after 60 s, as `worker_timeout`, a kernel fault. No command has a limit on its whole time. The server runs at most 64 calls at once, and refuses a call past that, saying so.

## A worked example: the bracket

The recorded session that M4's done test replays, [crates/silico-cli/tests/bracket/session.jsonl](../crates/silico-cli/tests/bracket/session.jsonl), designs the L-bracket of [its spec](../crates/silico-cli/tests/bracket/spec.md): two legs, 60 and 50 long, 40 wide, 5 thick; two 5.5 mm holes through each leg; the inside corner filleted at radius 5. Below are most of its calls (`tools/call`'s `name` and `arguments`) and the parts of their replies the agent acts on, abbreviated with `…`. [The M4 walkthrough](walkthrough/m4.md) goes through it step by step, with the values worked out by hand. It names its file at `open`; an agent with no name for the part yet would open it with `"path": null` instead, and give the path at its first `commit` (inside the transaction its edits are made in).

```
open        {"path": "bracket.silico", "create": true}
         →  session s1, revision 1; result {"created": true, "features": 0, …}
begin       {"session": "s1"}                                       → {"base": 1}
add_feature {"session": "s1", "revision": 1, "before": null, "feature": {"id": "s0000001", "type": "sketch",
             "name": "Bracket profile", "plane": "xz", "points": [{"id": "pa000001", "x": 0, "y": 0,
             "construction": false}, …], "lines": […], "circles": [], "arcs": [],
             "constraints": [{"id": "ka000001", "type": "horizontal", "line": "na000001"}, …,
             {"id": "ka000009", "type": "length", "line": "na000001", "value": 60, "driving": true}, …]}}
         →  revision 2
add_feature {"session": "s1", "revision": 2, "before": null, "feature": {"id": "p0000001", "type": "pad", "name": "Legs",
             "sketch": "s0000001", "extent": {"type": "one_side", "length": 4, "reversed": true}}}
         →  revision 3
check       {"session": "s1", "model": "current", "fresh": false}   → {"problems": [], …}
mass_properties {"session": "s1", "model": "current", "feature": null}
         →  {"bodies": [{"feature": "p0000001", "volume": 2100, …}]}
```

The spec's legs are 21,000 mm³, not 2,100: the pad is 4 deep where it should be 40. So the agent undoes the edit.

```
rollback    {"session": "s1"}                                       → {"restored": 1}, revision 4
begin       {"session": "s1"}                                       → {"base": 4}
add_feature …the same sketch, at revision 4; then the pad, "length": 40, at revision 5
mass_properties {"session": "s1", "model": "current", "feature": null}
         →  {"bodies": [{"feature": "p0000001", "volume": 21000, "area": 9850, …}]}
add_feature …a sketch of two circles on "xy" (s0000002), then
            {"id": "h0000001", "type": "pocket", "name": "Base holes", "base": "p0000001",
             "sketch": "s0000002", "extent": {"type": "through_all", "reversed": true}}
add_feature …the same through the upright, on "yz" (s0000003, h0000002), to revision 10
mass_properties {"session": "s1", "model": "current", "feature": null}
         →  {"bodies": [{"feature": "h0000002", "volume": 20524.834111, …}]}
query       {"session": "s1", "model": "current", "feature": null, "kind": "edge", "type": "line",
             "stable": true, "facing": null, "measures": [{"measure": "length", "at_least": 40, "at_most": 40}],
             "order": null, "limit": 10}
         →  {"elements": [{"name": "p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000001)", …}, …,
             {"name": "p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000004)", "stable": true,
             "start": [5, 0, 5], "end": [5, 40, 5], …}, …], "matched": 6, …}
```

Of the six edges, the one from (5, 0, 5) to (5, 40, 5) is the inside corner. The agent fillets it by the name `query` gave.

```
add_feature {"session": "s1", "revision": 10, "before": null, "feature": {"id": "f0000001", "type": "fillet",
             "name": "Inside corner", "base": "h0000002",
             "edges": ["p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000004)"], "radius": 5}}
commit      {"session": "s1", "path": null, "replace": false}
         →  {"written": true, "path": "bracket.silico",
             "refingerprinted": ["p0000001", "h0000001", "h0000002", "f0000001"], "problems": [], …}
check       {"session": "s1", "model": "current", "fresh": false}
         →  {"problems": [], "problems_total": 0, "warnings": [], "warnings_total": 0}
mass_properties {"session": "s1", "model": "current", "feature": null}
         →  {"bodies": [{"feature": "f0000001", "volume": 20739.435948, "area": 9930.398194,
             "center_of_mass": [18.019555, 20, 13.014015]}]}
query       …"kind": "face", "type": "plane", "facing": {"direction": [1, 0, 0], "within": 0},
             "order": {"by": "area", "descending": false}, "limit": 1
         →  {"elements": [{"name": "p0000001.pad.Face(G s0000001.sketch.Edge.na000002)", "area": 200, …}], …}
query       …"kind": "edge", "type": "circle", "measures": [{"measure": "radius", "at_least": 2.75, "at_most": 2.75}], "limit": 8
         →  the eight rims, the first "h0000001.pocket.Edge(G p0000001.pad.Face(G s0000001.sketch.Edge.na000003),
             G h0000001.pocket.Face(G s0000002.sketch.Edge.cb000001))", …
distance    {"session": "s1", "model": "current", "feature": null, "elements": ["h0000001.pocket.Edge(…cb000001))",
             "p0000001.pad.Face(G s0000001.sketch.Edge.na000002)"]}
         →  {"distance": 17.25, "from": [42.75, 12, 5], "to": [60, 12, 5], "center_to_element": 20, …}
render      {"session": "s1", "model": "current", "view": "top_front_right", "camera": null, "width": 800,
             "height": 600, "highlight": [the rim, the face], "to": "bracket.png", "replace": false}
         →  {"png_bytes": …, "path": "bracket.png", "width": 800, "height": 600, "camera": {…}}, and the PNG as an image
export      {"session": "s1", "format": "3mf", "path": "bracket.3mf", "replace": false, "features": null,
             "tolerance": 0.1}
         →  {"path": "bracket.3mf", "bytes": 148501, "objects": [{"feature": "f0000001", "name": "Inside corner",
             "triangles": 2180, "vertices": 1084, "volume": 20739.948255, "left_out": []}]}
close       {"session": "s1"}                                       → {}
```

By hand, the bracket's volume is 22,000 − 401.25π ≈ 20,739.4359 mm³, as `mass_properties` reads it. The 3MF's mesh holds 0.512 mm³ more, because its chords cut across the concave holes and fillet. The hole's centre is 20 from the end face, and its rim 17.25.
