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

Usage: python3 -I check-helix-hand.py <stress output.json>
"""

import json
import math
import struct
import sys

ALONE = 1e-5
BOOLEAN = 1e-4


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


def expected(n):
    """The case's volume by hand, and its helix's own."""
    turns = n["whole"] + bits(n["part"])
    area, r, _ = profile(n)
    helix = area * 2 * math.pi * r * turns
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
    if not helices:
        sys.exit("check-helix-hand: no helix in " + path)
    failures = []
    worst = {"alone": 0.0, "fuse": 0.0, "cut": 0.0}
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
        if entry["valid"] != 1:
            failures.append(f"{name}: not valid")
        if n["op"] == "alone":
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
          f"helix's volume: alone {worst['alone']:.2g}, fused {worst['fuse']:.2g}, cut {worst['cut']:.2g}")


if __name__ == "__main__":
    main(sys.argv[1])
