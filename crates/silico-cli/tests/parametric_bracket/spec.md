# The parametric bracket (M7.6's done test)

The spec an agent is given, with nothing but the MCP server (docs/roadmap/m7-parameters.md, *Exit tests*):

> Design the L-shaped mounting bracket in `bracket.silico`, in millimetres, driven by parameters, every length of its sketches and features an expression over them:
>
> - **Legs:** `length` 60 along x and `height` 50 up z, both `thickness` 5 thick and `width` 40 along y: the base from z = 0 up, the upright from x = 0.
> - **Holes:** two through each leg, `hole_d` 5.5 across, each 8 from the middle of the width, whatever the width is; the base's at x = `hole_x` 40, the upright's at z = `hole_z` 35.
> - **Inside corner:** filleted along the whole width, radius `fillet_r` 5.
>
> Save it. Then, for each of these changes to it, one parameter at a time and none of them saved, check it, measure its volume, and export it for printing and as a STEP file: `thickness` 6, `width` 50, `hole_d` 6.5.

## By hand

With t the thickness, W the width, d the holes' diameter, r = 5 the fillet's radius:

V = (60t + (50 − t)t)W − 4π(d/2)²t + W·r²(1 − π/4)

| | Legs | Holes | Fillet | Volume, mm³ |
|---|---|---|---|---|
| As specified | 525 · 40 = 21,000 | 4 · π · 2.75² · 5 = 151.25π | 1,000 − 250π | 22,000 − 401.25π ≈ 20,739.435948 |
| `thickness` 6 | 624 · 40 = 24,960 | 4 · π · 2.75² · 6 = 181.5π | 1,000 − 250π | 25,960 − 431.5π ≈ 24,604.402770 |
| `width` 50 | 525 · 50 = 26,250 | 151.25π | 1,250 − 312.5π | 27,500 − 463.75π ≈ 26,043.086407 |
| `hole_d` 6.5 | 21,000 | 4 · π · 3.25² · 5 = 211.25π | 1,000 − 250π | 22,000 − 461.25π ≈ 20,550.940389 |

- Bounding box: [0, 0, 0] to [60, W, 50].
- The holes' centres along y: W/2 ∓ 8, so 12 and 28, and 17 and 33 at `width` 50.
- The corner filleted: from (t, 0, t) to (t, W, t).
