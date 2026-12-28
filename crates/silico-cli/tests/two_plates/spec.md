# The two plates (a part of two bodies, drilled together)

The spec an agent is given, with nothing but the MCP server ([docs/roadmap/import-and-bodies.md](../../../../docs/roadmap/import-and-bodies.md), B1): two plates in one part that touch and stay two bodies, and the holes an M8 screw needs in each, drilled from one sketch.

> Design two plates in `plates.silico`, in millimetres, every sketch fully defined. They stay two bodies.
>
> - **A parameter** `top_t`, the upper plate's thickness: 10.
> - **Lower plate:** 60 (x) by 40 (y) from the origin, sketched on `xy` and padded 15 up.
> - **Upper plate:** the same outline, sketched on the lower plate's top face and padded `top_t` up, with no `base`, so it doesn't join the lower plate. Commit.
> - **Holes:** two points on the upper plate's top face, at (15, 20) and (45, 20), and a hole at each through both plates, from that one sketch: ⌀9 through the upper plate, clear of the screw; and, in the lower, ⌀6.8 for tapping, 12 deep below the plates' joint to the shoulder of a 118° drill point.
>
> Drill both plates in one transaction, so the file gets both holes or neither. Check the model, find the holes' walls, measure each body, and measure the distance between the plates where they meet. Then try each of these and roll it back: the upper plate 12 thick; the first point's hole moved to x = 20 (the second is placed from it); the drilled plates joined in one body; the plates joined first and then drilled once; a slot right across the upper plate, and a lug on the lower that misses it; and the upper plate's outline drawn again as another sketch. Export both bodies as `plates.3mf` (0.1 mm) and `plates.step`.

## What it holds

A `hole` drills one body, its `base`. A sketch is used, not consumed, so one sketch's points drill as many bodies as there are holes on it, each with its own diameter and depth: what SolidWorks' feature scope does in one feature takes a feature a body here.

- **Contact joins nothing.** The upper plate stands on the lower and is still a body of its own: only a `base` or a boolean joins two bodies.
- **Each body's walls have names of their own,** by the hole and the point: `h0000001.hole.Face(G wall s0000003.sketch.Vertex.e0000001)` in the upper plate and `h0000002.hole.Face(G wall s0000003.sketch.Vertex.e0000001)` below it.
- **Both holes or neither.** The agent first misspells the parameter in the second hole's depth, which is refused; it rolls the transaction back, and the file is as it was. Undone to where only the points were there, both holes go; redone, both come back.

## By hand

| Body | Volume |
|---|---|
| Upper plate, 60 · 40 · 10 | 24,000 |
| Two holes through it, π · 4.5² · 10 = 202.5π each | −405π |
| **Upper plate, drilled** | **24,000 − 405π ≈ 22,727.654975 mm³** |
| Lower plate, 60 · 40 · 15 | 36,000 |
| Two holes to the shoulder, π · 3.4² · 12 = 138.72π each | −277.44π |
| Their drill points, cones ⌀6.8 and 118°, so 3.4/tan 59° ≈ 2.042926 deep: π · 3.4² · 2.042926/3 each | −15.744151π |
| **Lower plate, drilled** | **36,000 − 293.184151π ≈ 35,078.934827 mm³** |

- **The holes' walls:** cylinders about (15, 20) and (45, 20), along z, r 4.5 above and r 3.4 below: four, two a body.
- **Where the plates meet:** z = 15; the distance between the upper plate's underside and the lower plate's top is 0. The lower holes' shoulders are at z = 15 − 12 = 3 and their tips at z ≈ 0.957, inside the plate.
- **The upper plate 12 thick:** 28,800 − 486π ≈ 27,273.185970 mm³. The lower plate is unchanged, its holes still 12 deep below the joint (their depth is `top_t + 12` from the sketch, now 24), and the distance is still 0.
- **The first point at x = 20:** the second is 30 from it, so at x = 50. All four walls move, in both bodies; neither volume changes.
- **Joined after drilling:** one body, 60,000 − 698.184151π ≈ 57,806.589802 mm³: the plates' volumes added, since they share a face and no space. The four walls keep their names.
- **Joined, then drilled ⌀9 once through:** one body, 60,000 − 2 · π · 4.5² · 25 = 60,000 − 1,012.5π ≈ 56,819.137438 mm³, with one wall a point: the hole that crosses the joint is one cylinder.
- **What a part's features refuse of two bodies:** a slot 4 wide across the upper plate leaves it in two, and a lug sketched at x = 100 with the lower plate its base doesn't reach it. Each is `kernel_failed`, "the result is 2 solids": one feature makes one solid.
- **The upper outline drawn again:** the face the points are on is named from the outline's sketch, so with another sketch it's gone. The points' sketch is `reference_broken`, naming the face that's gone, and both holes are blocked: neither is drilled anywhere else. It has no candidates, not even the plate's new top face, since a candidate shares something with the broken name, and nothing made from the old outline is left.
- **Areas:** the upper plate 6,800 + 99π ≈ 7,111.017673 mm² (12 thick, 7,200 + 135π), and the lower 7,800 + (140.08 + 23.12/sin 59°)π ≈ 8,324.811108; joined after drilling, their sum less both sides of the joint's face, 2(2,400 − 40.5π), so 10,890.297786; joined, then drilled, 9,800 + 369π ≈ 10,959.247689.
- **Faces, edges, vertices:** 8, 18, 12 above and 10, 22, 14 below, a drill point's tip counting an edge of no length.
- **Bounding boxes:** the upper plate [0, 0, 15] to [60, 40, 25], the lower [0, 0, 0] to [60, 40, 15].
