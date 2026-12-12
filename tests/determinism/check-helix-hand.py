"""Check the stress test's helices against their values by hand (docs/ports/helix.md, section 3).

Each helix entry carries its case's numbers as exact bits. From them alone, never from
OCCT's measures of its parts, each volume is worked out by Pappus: a profile of area A whose
centroid is r from the axis, swept T turns at a pitch above its span along the axis, makes
A * 2 pi r * T. A rectangle from a to b across the axis straddling a coaxial cylinder of
radius c, the cylinder spanning the helix along the axis, has the part inside it, (c - a) h
at (a + c) / 2, swept by Pappus too: fused, the cylinder plus the helix less that part's
sweep; cut, the cylinder less it.

A helix alone must be within 1e-5 of its volume; a fused or cut one within 1e-4 of its
helix's own volume, not the result's, so a boolean that does nothing (at least a sixteenth
of the helix off: each straddle keeps c - a and b - c at least a quarter of b - a) fails.
Every result must be one valid solid, and a helix alone must have the faces, edges, and
vertices an edge a turn gives: each profile curve a face in each turn, and the two ends.

The volume can't tell the hand, the direction, or the pitch: a screw motion sweeps the same
volume whichever way it turns or however fast it rises. So a helix alone must also have its
centre of mass by hand, within 1e-5 of its box's diagonal. In the case's frame (x toward
the profile, z the axis, y = z x x), a point (u, w) of the profile turned by t rides to
(u cos t, s u sin t, w + d p t / 2 pi), where d is -1 when reversed and s is d, negated
for a left hand, and the volume element is u du dw dt. Over T turns, Th = 2 pi T:
  V = Th I1,  x V = I2 sin Th,  y V = s I2 (1 - cos Th),
  z V = Th J + d (p / 2 pi) I1 Th^2 / 2,
with I1, I2, and J the profile's integrals of u, u^2, and u w.

Usage: python3 -I check-helix-hand.py <stress output.json>
"""

import json
import math
import struct
import sys

ALONE = 1e-5
BOOLEAN = 1e-4
CENTRE = 1e-5  # of the box's diagonal
HELICES = 60  # stress.cpp's kHelices


def bits(h):
    return struct.unpack(">d", bytes.fromhex(h))[0]


def profile(n):
    """The profile's area, its centroid's distance from the axis, and its curve count."""
    kind, pts = n["profile"], [bits(h) for h in n["points"]]
    if kind == "disc":
        x, _, rho = pts
        return math.pi * rho * rho, x, 1
    xs, zs = pts[0::2], pts[1::2]
    m = len(xs)
    area2 = sum(xs[i] * zs[(i + 1) % m] - xs[(i + 1) % m] * zs[i] for i in range(m))
    # The first moment about the axis, x over the polygon, by its triangles' centroids.
    moment6 = sum((xs[i] + xs[(i + 1) % m]) * (xs[i] * zs[(i + 1) % m] - xs[(i + 1) % m] * zs[i])
                  for i in range(m))
    return abs(area2) / 2, moment6 / (3 * area2), m


def moments(n):
    """The profile's integrals of u, u^2, and u w over its area, in the case's frame."""
    pts = [bits(h) for h in n["points"]]
    if n["profile"] == "disc":
        x, z, rho = pts
        area = math.pi * rho * rho
        return area * x, area * (x * x + rho * rho / 4), area * x * z
    us, ws = pts[0::2], pts[1::2]
    m = len(us)
    i1 = i2 = j = area2 = 0.0
    for i in range(m):
        u0, w0, u1, w1 = us[i], ws[i], us[(i + 1) % m], ws[(i + 1) % m]
        c = u0 * w1 - u1 * w0
        area2 += c
        i1 += (u0 + u1) * c / 6
        i2 += (u0 * u0 + u0 * u1 + u1 * u1) * c / 12
        j += (2 * u0 * w0 + u0 * w1 + u1 * w0 + 2 * u1 * w1) * c / 24
    sign = 1 if area2 > 0 else -1
    return sign * i1, sign * i2, sign * j


def centre(n):
    """A helix alone's centre of mass by hand, in the model's coordinates."""
    f = [bits(h) for h in n["frame"]]
    origin, z, x = f[0:3], f[3:6], f[6:9]
    y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]]
    i1, i2, j = moments(n)
    turns = n["whole"] + bits(n["part"])
    th = 2 * math.pi * turns
    d = -1 if n["reversed"] == 1 else 1
    s = -d if n["hand"] == "left" else d
    volume = th * i1
    local = (i2 * math.sin(th) / volume,
             s * i2 * (1 - math.cos(th)) / volume,
             (th * j + d * bits(n["pitch"]) / (2 * math.pi) * i1 * th * th / 2) / volume)
    return [origin[k] + local[0] * x[k] + local[1] * y[k] + local[2] * z[k] for k in range(3)]


def expected(n):
    """The case's volume by hand, and its helix's own."""
    turns = n["whole"] + bits(n["part"])
    area, r, _ = profile(n)
    helix = area * 2 * math.pi * r * turns
    assert helix > 0, f"a helix's volume by hand must be above 0: {n}"
    if n["op"] == "alone":
        return helix, helix
    a, z0, b, _, _, z1 = [bits(h) for h in n["points"][:6]]
    c, start, end = [bits(h) for h in n["cylinder"]]
    assert a < c < b and c - a >= (b - a) / 4 * (1 - 1e-12) and b - c >= (b - a) / 4 * (1 - 1e-12), n
    cylinder = math.pi * c * c * (end - start)
    inside = (c - a) * (z1 - z0) * math.pi * (a + c) * turns
    if n["op"] == "fuse":
        return cylinder + helix - inside, helix
    return cylinder - inside, helix


def main(path):
    run = json.load(open(path))
    helices = {k: v for k, v in run.items() if k.startswith("helix")}
    if sorted(helices) != [f"helix{k:03d}" for k in range(HELICES)]:
        sys.exit(f"check-helix-hand: {path} has helices {sorted(helices)}, not helix000 to helix{HELICES - 1:03d}")
    failures = []
    worst = {"alone": 0.0, "fuse": 0.0, "cut": 0.0, "centre": 0.0}
    for name, entry in sorted(helices.items()):
        n = entry["helix"]
        if "error" in entry:
            failures.append(f"{name}: {entry['error']}")
            continue
        volume = bits(entry["volume"][0])
        want, helix = expected(n)
        error = abs(volume - want) / helix
        bound = ALONE if n["op"] == "alone" else BOOLEAN
        worst[n["op"]] = max(worst[n["op"]], error)
        if not error <= bound:
            failures.append(f"{name} ({n['op']}): volume {volume!r}, by hand {want!r}, off by {error:.3g} of its helix's")
        if entry["valid"] != 1 or entry["solids"] != 1:
            failures.append(f"{name}: not one valid solid (valid {entry['valid']}, {entry['solids']} solids)")
        if n["op"] == "alone":
            box = [bits(entry[k][0]) for k in ("bx0", "by0", "bz0", "bx1", "by1", "bz1")]
            diagonal = math.dist(box[0:3], box[3:6])
            got = [bits(entry[k][0]) for k in ("cx", "cy", "cz")]
            off = math.dist(got, centre(n)) / diagonal
            worst["centre"] = max(worst["centre"], off)
            if not off <= CENTRE:
                failures.append(f"{name}: centre of mass {got}, by hand {centre(n)}, off by {off:.3g} of its box's diagonal")
            curves = profile(n)[2]
            edges = n["whole"] + (1 if bits(n["part"]) > 0 else 0)
            # A disc's circle has one vertex, so it sweeps one seam a turn, as a polygon's
            # corner sweeps one edge.
            want_counts = f"{curves * edges + 2}/{curves * (2 * edges + 1)}/{curves * (edges + 1)}"
            if entry["counts"] != want_counts:
                failures.append(f"{name}: counts {entry['counts']}, by hand {want_counts}")
    for f in failures:
        print("check-helix-hand:", f, file=sys.stderr)
    if failures:
        sys.exit(1)
    print(f"check-helix-hand: {len(helices)} helices match their volumes by hand; the worst, of its "
          f"helix's volume: alone {worst['alone']:.2g}, fused {worst['fuse']:.2g}, cut {worst['cut']:.2g}; "
          f"the worst centre of mass alone, of its box's diagonal: {worst['centre']:.2g}")


if __name__ == "__main__":
    main(sys.argv[1])
