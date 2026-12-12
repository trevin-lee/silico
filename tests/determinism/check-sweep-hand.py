"""The stress test's sweeps, checked by hand (docs/ports/sweep.md, section 8, M6.S1).

Usage: python3 -I check-sweep-hand.py <run.json>

Each sweep entry carries its case's geometry as exact bits: the profile's plane and loops, and
the path's curves. From them alone, never from OCCT's measures, this works out:

- the profile's area and centroid, by Green's theorem over its loops (lines, and arcs and
  circles walked about the plane's normal or against it);
- where a closed path crosses the profile's plane nearest the outer loop's centroid, and how
  far along the path that is, which OCCT's placement of every loop must equal;
- the volume a sweep that doesn't cross itself has: along a line, the profile's area times the
  line's length times the cosine of its angle to the profile's normal (Cavalieri); along an arc,
  the arc's angle times the area times the normal's component along the turn of the centroid
  about the arc's axis (Pappus, for a profile at an angle: d/dθ of the volume is
  ∬ n · (a × (q − c)) dA, which is linear in q, so the centroid's), the profile carried rigidly
  along (`follow`); or the area times the path's rise along the normal, the profile translated
  (`fixed`, a path that never turns back toward the profile's plane).

It also applies the core's rules (docs/ports/sweep.md, section 7, and decisions 4 and 6), which
stand in for OCCT's self-interference check, too costly to run on a rebuild: a profile carried
along an arc must not reach past the arc's axis (touching it at a point is allowed, an edge along
it isn't), and a closed path isn't swept `fixed` (it folds back on itself). Every case the rules
take must be valid and not inside out, have the volume worked out here to 1e-7 of it, the faces
a wall for each profile edge and path curve (each pairing one of each, by OCCT's history) and the
two ends on an open path, and each loop placed where the core would place it. Each probe of
section 2 must also have the volume the note worked out another way, or the note's verdict. The
verdicts of the cases the rules refuse are counted: what OCCT would have built without them.
"""

import json
import math
import struct
import sys

TOLERANCE = 1e-7  # relative, on a volume
PLACE_TOLERANCE = 1e-7  # mm along the path, as the kernel's check (docs/ports/sweep.md, section 7)

PI = math.pi
# The port note's section 2: each probe's verdict and volume, worked out another way.
PROBES = {
    "S1": PI,
    "S3": 200 * PI,
    "S4": 40 * PI**2,
    "S5": 4 * PI * (50 + 5 * PI),
    "S5_square": 16 * (50 + 5 * PI),
    "S5_annulus": 3 * PI * (50 + 5 * PI),
    "S9": 40 * PI,
    "S10": 80 * PI,
    "S11": 30 * PI,
    "S8": 160 * PI**2,
    "S8b": 4 * PI * (80 + 20 * PI),
    "S8c": 160 * PI**2,
    "S8_annulus": 120 * PI**2,
    "S13": 120 * PI,
    "S13_fixed": 320,
    "S14": 80 * PI / 3,
    "S12b": 13.5 * PI**2,
    "S12c_away": 550 * PI,
}
# The probes the core's rules refuse, or OCCT builds wrong (section 2): what the rules say, and
# OCCT's verdict without them.
PROBE_VERDICTS = {
    # Too tight: OCCT builds it valid, +370.110165, overlapping itself.
    "S12": ("past an axis", "built"),
    "S12c": ("past an axis", "invalid"),
    "S12_edge_on_axis": ("an edge on an axis", "not done"),
    # A closed path swept fixed folds back on itself, its volume none.
    "S8_fixed": ("closed fixed", "inside out"),
    # A path that comes back past its start: no rule refuses it, and OCCT builds it as
    # FreeCAD does, valid, its overlap counted twice (a known wrong result, decision 6).
    "S23": (None, "built"),
}
PROBES["S23"] = 4 * PI * (29 + 15 * PI)


def num(h):
    return struct.unpack(">d", bytes.fromhex(h))[0]


def vec(hs):
    return [num(h) for h in hs]


def add(a, b):
    return [a[i] + b[i] for i in range(3)]


def sub(a, b):
    return [a[i] - b[i] for i in range(3)]


def mul(a, s):
    return [a[i] * s for i in range(3)]


def dot(a, b):
    return sum(a[i] * b[i] for i in range(3))


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def norm(a):
    return math.sqrt(dot(a, a))


def unit(a):
    return mul(a, 1 / norm(a))


def rotate(v, axis, angle):
    """`v` turned `angle` about the unit `axis` through the origin (Rodrigues)."""
    c, s = math.cos(angle), math.sin(angle)
    return add(add(mul(v, c), mul(cross(axis, v), s)), mul(axis, dot(axis, v) * (1 - c)))


def curve(k):
    out = {"kind": k["kind"], "a": vec(k["a"])}
    if "b" in k:
        out["b"] = vec(k["b"])
    if "c" in k:
        out["c"], out["r"], out["axis"] = vec(k["c"]), num(k["r"]), vec(k["axis"])
    return out


def turn(k):
    """An arc's angle, counter-clockwise about its axis from its start to its end, in (0, 2π];
    a circle's, a whole turn."""
    if k["kind"] == "circle":
        return 2 * PI
    e = sub(k["a"], k["c"])
    f = sub(k["b"], k["c"])
    angle = math.atan2(dot(k["axis"], cross(e, f)), dot(e, f))
    return angle if angle > 1e-12 else angle + 2 * PI


def length(k):
    if k["kind"] == "line":
        return norm(sub(k["b"], k["a"]))
    return k["r"] * turn(k)


def point_at(k, s):
    """The point `s` along the curve from its start."""
    if k["kind"] == "line":
        return add(k["a"], mul(unit(sub(k["b"], k["a"])), s))
    return add(k["c"], rotate(sub(k["a"], k["c"]), k["axis"], s / k["r"]))


def tangent_at(k, s):
    if k["kind"] == "line":
        return unit(sub(k["b"], k["a"]))
    return unit(cross(k["axis"], sub(point_at(k, s), k["c"])))


def profile_moments(plane, loops):
    """The profile's area and centroid (3D), by Green's theorem in its plane's (u, v)."""
    origin, n, x = plane
    y = cross(n, x)

    def uv(p):
        d = sub(p, origin)
        return dot(d, x), dot(d, y)

    area = mu = mv = 0.0
    for loop in loops:
        for k in loop:
            if k["kind"] == "line":
                (u0, v0), (u1, v1) = uv(k["a"]), uv(k["b"])
                area += 0.5 * (u0 * v1 - u1 * v0)
                mu += (v1 - v0) / 2 * (u0 * u0 + u0 * u1 + u1 * u1) / 3
                mv -= (u1 - u0) / 2 * (v0 * v0 + v0 * v1 + v1 * v1) / 3
                continue
            cu, cv = uv(k["c"])
            r = k["r"]
            au, av = uv(k["a"])
            a = math.atan2(av - cv, au - cu)
            b = a + (1 if dot(k["axis"], n) > 0 else -1) * turn(k)
            sa, sb, ca, cb = math.sin(a), math.sin(b), math.cos(a), math.cos(b)
            area += 0.5 * (r * cu * (sb - sa) - r * cv * (cb - ca) + r * r * (b - a))
            # ∬u dA = ∮ u²/2 dv; ∬v dA = -∮ v²/2 du, u = cu + r cos φ, v = cv + r sin φ.
            icos = sb - sa
            icos2 = (b - a) / 2 + (math.sin(2 * b) - math.sin(2 * a)) / 4
            icos3 = (sb - sb**3 / 3) - (sa - sa**3 / 3)
            mu += 0.5 * (r * cu * cu * icos + 2 * cu * r * r * icos2 + r**3 * icos3)
            isin = -(cb - ca)
            isin2 = (b - a) / 2 - (math.sin(2 * b) - math.sin(2 * a)) / 4
            isin3 = (-cb + cb**3 / 3) - (-ca + ca**3 / 3)
            mv += 0.5 * (r * cv * cv * isin + 2 * cv * r * r * isin2 + r**3 * isin3)
    centroid = add(origin, add(mul(x, mu / area), mul(y, mv / area)))
    return area, centroid


def crossings(path, plane):
    """Each point where the path meets the profile's plane: (curve, distance along it, point)."""
    origin, n, _ = plane
    out = []
    for i, k in enumerate(path):
        if k["kind"] == "line":
            d0, d1 = dot(sub(k["a"], origin), n), dot(sub(k["b"], origin), n)
            if d0 == d1:
                continue
            t = d0 / (d0 - d1)
            if -1e-12 <= t <= 1 + 1e-12:
                out.append((i, t * length(k)))
            continue
        e = sub(k["a"], k["c"])
        f = cross(k["axis"], e)
        # n · (c - O) + cos φ (n · e) + sin φ (n · f) = 0, φ from the start.
        p, q, h = dot(n, e), dot(n, f), dot(n, sub(k["c"], origin))
        amp = math.hypot(p, q)
        if amp == 0 or abs(h) > amp:
            continue
        delta = math.atan2(q, p)
        for phi in (delta + math.acos(-h / amp), delta - math.acos(-h / amp)):
            phi %= 2 * PI
            if phi <= turn(k) + 1e-12:
                out.append((i, phi * k["r"]))
    return [(i, s, point_at(path[i], s)) for i, s in out]


def walk(path, start_curve, start_along):
    """The path walked once round from a point on it: (curve, from, to) pieces."""
    pieces = [(start_curve, start_along, length(path[start_curve]))]
    for j in range(1, len(path)):
        i = (start_curve + j) % len(path)
        pieces.append((i, 0.0, length(path[i])))
    if start_along > 0:
        pieces.append((start_curve, 0.0, start_along))
    return pieces


def reaches_past_axis(path, pieces, loops, plane, normal):
    """The core's rule along each arc (follow): the profile, carried rigidly along the path to
    the arc, must stay on the near side of the arc's axis, where d/dθ of the swept volume,
    n · (a × (q − c)), changes sign: max over the profile of (q − c) · u ≤ 0, u = a × n
    normalized (for a profile square to the path, the reach toward the arc's centre no more
    than its radius). Returns None if every arc keeps it, "past" if one reaches past, "edge" if
    an edge of the profile lies along an axis."""
    origin, n0, _ = plane
    first = path[pieces[0][0]]
    n0 = normal if dot(normal, tangent_at(first, pieces[0][1])) > 0 else mul(normal, -1)
    # The motion carrying the profile from where it is: q ↦ Q q + t, Q's columns.
    cols = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    t = [0.0, 0.0, 0.0]

    def back(v, point):
        """A vector (or point) of the moved frame, in the profile's own."""
        w = sub(v, t) if point else v
        return [dot(cols[0], w), dot(cols[1], w), dot(cols[2], w)]

    outer = loops[0]
    scale = max(1.0, max(norm(sub(k["a"], origin)) for k in outer))
    worst = None
    for i, s0, s1 in pieces:
        k = path[i]
        if s1 <= s0:
            continue
        if k["kind"] == "line":
            t = add(t, mul(unit(sub(k["b"], k["a"])), s1 - s0))
            continue
        c0, a0 = back(k["c"], True), back(k["axis"], False)
        u = unit(cross(a0, n0))
        values = []
        on_axis_edge = False
        for e in outer:
            if e["kind"] == "line":
                fa, fb = dot(sub(e["a"], c0), u), dot(sub(e["b"], c0), u)
                values += [fa, fb]
                if abs(fa) <= 1e-9 * scale and abs(fb) <= 1e-9 * scale:
                    on_axis_edge = True
                continue
            w = sub(u, mul(n0, dot(u, n0)))
            values.append(dot(sub(e["a"], c0), u))
            if norm(w) > 0:
                top = add(e["c"], mul(unit(w), e["r"]))
                ea = sub(e["a"], e["c"])
                angle = math.atan2(dot(e["axis"], cross(ea, sub(top, e["c"]))), dot(ea, sub(top, e["c"])))
                angle %= 2 * PI
                if angle <= turn(e):
                    values.append(dot(sub(top, c0), u))
        reach = max(values)
        if reach > 1e-9 * scale:
            return "past"
        if on_axis_edge:
            worst = "edge"
        theta = (s1 - s0) / k["r"]
        cols = [rotate(col, k["axis"], theta) for col in cols]
        t = add(k["c"], rotate(sub(t, k["c"]), k["axis"], theta))
    return worst


def follow_volume(path, pieces, area, centroid, normal):
    """The volume swept by the profile carried rigidly along the pieces (Cavalieri on lines,
    Pappus on arcs), its normal taken along the path's direction where it starts."""
    first = path[pieces[0][0]]
    n = normal if dot(normal, tangent_at(first, pieces[0][1])) > 0 else mul(normal, -1)
    g = centroid
    volume = 0.0
    for i, s0, s1 in pieces:
        k = path[i]
        if s1 <= s0:
            continue
        if k["kind"] == "line":
            d = unit(sub(k["b"], k["a"]))
            volume += area * dot(n, d) * (s1 - s0)
            g = add(g, mul(d, s1 - s0))
        else:
            theta = (s1 - s0) / k["r"]
            volume += theta * area * dot(n, cross(k["axis"], sub(g, k["c"])))
            g = add(k["c"], rotate(sub(g, k["c"]), k["axis"], theta))
            n = rotate(n, k["axis"], theta)
    return volume


def main(path_):
    run = json.load(open(path_))
    failures = []
    verdicts = {}
    checked = 0
    worst = 0.0
    for key, entry in run.items():
        if not key.startswith("sweep"):
            continue
        case = entry["sweep"]
        expect = case["expect"]
        o, nn, xx = (vec(v) for v in case["plane"])
        plane = (o, nn, xx)
        loops = [[curve(k) for k in loop] for loop in case["loops"]]
        path = [curve(k) for k in case["path"]]
        is_probe = key.startswith("sweep_")

        def fail(why):
            failures.append(f"{key} ({expect}): {why}")

        if "error" in entry:
            verdict = "threw"
        elif "not_done" in entry:
            verdict = "not done"
        elif not entry["valid"]:
            verdict = "invalid"
        elif num(entry["volume"][0]) < 0:
            verdict = "inside out"
        else:
            verdict = "built"
        open_ = case["open"] == 1
        total = sum(length(k) for k in path)
        area, centroid = profile_moments(plane, loops)
        if open_:
            pieces = walk(path, 0, 0.0)
        else:
            found = crossings(path, plane)
            if not found:
                fail("the closed path never meets the profile's plane")
                continue
            i, s, _ = min(found, key=lambda f: norm(sub(f[2], centroid)))
            pieces = walk(path, i, s)
            along = sum(length(path[j]) for j in range(i)) + s
        # The core's rules.
        if case["orientation"] == "fixed":
            refused = None if open_ else "closed fixed"
        else:
            refused = reaches_past_axis(path, pieces, loops, plane, nn)
            refused = {None: None, "past": "past an axis", "edge": "an edge on an axis"}[refused]
        group = ("probe" if is_probe else expect) + (f", refused ({refused})" if refused else "")
        verdicts.setdefault(group, {}).setdefault(verdict, []).append(key)

        if expect in PROBE_VERDICTS:
            want_refused, want = PROBE_VERDICTS[expect]
            if refused != want_refused:
                fail(f"the core's rules say {refused}, the note's {want_refused}")
            if verdict != want:
                fail(f"OCCT's verdict is {verdict}, the note's {want}")
            if expect in PROBES and abs(num(entry["volume"][0]) - PROBES[expect]) / PROBES[expect] > TOLERANCE:
                fail(f"volume {num(entry['volume'][0])!r}, the note's {PROBES[expect]!r}")
            continue
        if refused:
            continue

        # A case the rules take.
        checked += 1
        if verdict != "built":
            fail(f"not built: {verdict}")
            continue
        if open_:
            if any(abs(num(p)) > PLACE_TOLERANCE for p in entry["placements"]):
                fail(f"an open path's loop placed off its start: {[num(p) for p in entry['placements']]}")
        else:
            for p in entry["placements"]:
                off = (num(p) - along) % total
                off = min(off, total - off)
                if off > PLACE_TOLERANCE:
                    fail(f"a loop placed {num(p)!r} along, the crossing {along!r}")
        if case["orientation"] == "follow":
            want = follow_volume(path, pieces, area, centroid, nn)
        else:
            end = point_at(path[-1], length(path[-1]))
            want = area * abs(dot(nn, sub(end, path[0]["a"])))
        got = num(entry["volume"][0])
        error = abs(got - abs(want)) / abs(want)
        worst = max(worst, error)
        if error > TOLERANCE:
            fail(f"volume {got!r}, by hand {abs(want)!r} ({error:.1e})")
        if expect in PROBES:
            note = PROBES[expect]
            if abs(got - note) / note > TOLERANCE:
                fail(f"volume {got!r}, the note's {note!r}")
        # The faces: a wall for each profile edge and path curve, each from one of each, and
        # the two ends of an open path.
        edges = sum(len(loop) for loop in loops)
        walls = entry["walls"].split()
        ends = [w for w in walls if w in ("F", "L")]
        pairs = [w for w in walls if w not in ("F", "L")]
        if sorted(ends) != (["F", "L"] if open_ else []):
            fail(f"its ends: {ends}")
        want_pairs = {f"{e}.{c}" for e in range(1, edges + 1) for c in range(1, len(path) + 1)}
        if len(pairs) != len(want_pairs) or set(pairs) != want_pairs:
            fail(f"its walls aren't one for each profile edge and path curve: {entry['walls']}")
        faces = int(entry["counts"].split("/")[0])
        if faces != len(walls):
            fail(f"{faces} faces, {len(walls)} accounted for")

    for group in sorted(verdicts):
        counts = ", ".join(f"{v} {len(k)}" for v, k in sorted(verdicts[group].items()))
        print(f"sweeps, {group}: {counts}")
    if failures:
        print("check-sweep-hand: FAILED", file=sys.stderr)
        for f in failures:
            print("  " + f, file=sys.stderr)
        sys.exit(1)
    print(f"check-sweep-hand: {checked} sweeps match their values by hand (worst volume {worst:.1e})")


if __name__ == "__main__":
    main(sys.argv[1])
