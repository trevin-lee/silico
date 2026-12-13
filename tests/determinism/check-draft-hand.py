"""Check the stress test's draft probes (M6.14) against their values by hand.

docs/ports/draft.md, section 2, works each probed draft's volume by hand. This script
works out each probe's solid again from the geometry alone (no OCCT): where each drafted
face ends up, and from that the solid's volume, centre of mass, and bounding box. It
holds a stress run's entries to them: each built draft's volume, centre, and box within
1e-6, its validity, and the faces it drafted; each draft that changes nothing keeps every
element; and each refusal is the step, status, and element the note found. Every probe
(draft_<row>) and random draft (draft000 on) must map its elements one to one, decision 5's
rule; for OCCT's own draft tests (draft_occt_<file>) and the harder random drafts
(draft_hard000 on) it's counted.

Usage: python3 -I check-draft-hand.py <run.json>
"""

import json
import math
import struct
import sys

TOLERANCE = 1e-6


def tan(degrees):
    return math.tan(math.radians(degrees))


t5 = tan(5)


def number(entry, key):
    """A measure's exact bits, not the six digits printed beside them."""
    return struct.unpack(">d", bytes.fromhex(entry[key][0]))[0]


# Polynomials in z, their coefficients from the constant up.


def integral(poly, lo, hi):
    return sum(c * (hi ** (k + 1) - lo ** (k + 1)) / (k + 1) for k, c in enumerate(poly))


def times(p, q):
    out = [0.0] * (len(p) + len(q) - 1)
    for i, a in enumerate(p):
        for j, b in enumerate(q):
            out[i + j] += a * b
    return out


def plus(p, q, scale=1.0):
    n = max(len(p), len(q))
    p = p + [0.0] * (n - len(p))
    q = q + [0.0] * (n - len(q))
    return [a + scale * b for a, b in zip(p, q)]


def at(poly, z):
    return sum(c * z ** k for k, c in enumerate(poly))


class Solid:
    """A solid by its sections across z from lo to hi: each one's area, and its first
    moments in x and y (polynomials in z), and the solid's box."""

    def __init__(self, area, moment_x, moment_y, lo, hi, box):
        self.volume = integral(area, lo, hi)
        self.centre = (
            integral(moment_x, lo, hi) / self.volume,
            integral(moment_y, lo, hi) / self.volume,
            integral(times([0.0, 1.0], area), lo, hi) / self.volume,
        )
        self.box = box


def rectangle(x0, x1, y0, y1, lo, hi):
    """Sections x0 to x1 by y0 to y1, each linear in z, so the box is at the ends."""
    dx, dy = plus(x1, x0, -1), plus(y1, y0, -1)
    area = times(dx, dy)
    mx = [c / 2 for c in times(plus(times(x1, x1), times(x0, x0), -1), dy)]
    my = [c / 2 for c in times(dx, plus(times(y1, y1), times(y0, y0), -1))]
    ends = (lo, hi)
    box = (
        min(at(x0, z) for z in ends), min(at(y0, z) for z in ends), lo,
        max(at(x1, z) for z in ends), max(at(y1, z) for z in ends), hi,
    )
    return Solid(area, mx, my, lo, hi, box)


def sides_drafted(lean, neutral, lo=0.0, hi=10.0, side=10.0, low=0.0):
    """A box's four sides each leaning in by `lean` per unit z above z = `neutral`."""
    inner = [low - lean * neutral, lean]
    outer = [low + side + lean * neutral, -lean]
    return rectangle(inner, outer, inner, outer, lo, hi)


def x_side_drafted(lean, lo=0.0, hi=10.0):
    """A 10 box's x = 10 side leaning in by `lean` per unit z above z = 0."""
    return rectangle([0.0], [10.0, -lean], [0.0], [10.0], lo, hi)


def round_drafted(radius, lean):
    """A solid of revolution about z, its radius `radius` at z = 0, less `lean` per unit z."""
    r = [radius, -lean]
    area = [math.pi * c for c in times(r, r)]
    big = max(radius, radius - 10 * lean)
    return Solid(area, [0.0], [0.0], 0.0, 10.0, (-big, -big, 0.0, big, big, 10.0))


def centred(area):
    """A section of `area` (a polynomial in z) centred at (5, 5), in the 10 cube's box."""
    return Solid(area, [5 * c for c in area], [5 * c for c in area], 0.0, 10.0,
                 (0.0, 0.0, 0.0, 10.0, 10.0, 10.0))


def polygon_moments(points):
    """A polygon's area, its first moments, and its second, in its two coordinates."""
    a = s1 = s2 = s11 = s12 = s22 = 0.0
    for (x0, z0), (x1, z1) in zip(points, points[1:] + points[:1]):
        cross = x0 * z1 - x1 * z0
        a += cross / 2
        s1 += (x0 + x1) * cross / 6
        s2 += (z0 + z1) * cross / 6
        s11 += (x0 * x0 + x0 * x1 + x1 * x1) * cross / 12
        s22 += (z0 * z0 + z0 * z1 + z1 * z1) * cross / 12
        s12 += (x0 * z1 + 2 * x0 * z0 + 2 * x1 * z1 + x1 * z0) * cross / 24
    return a, s1, s2, s11, s12, s22


def d_turned():
    """D: the 10 cube's top turned 45 degrees about its line on x = 0, to z = 10 + x."""
    a, sx, sz, _, _, _ = polygon_moments([(0.0, 0.0), (10.0, 0.0), (10.0, 20.0), (0.0, 10.0)])
    solid = Solid([10 * a], [0.0], [0.0], 0.0, 1.0, (0.0, 0.0, 0.0, 10.0, 10.0, 20.0))
    solid.centre = (sx / a, 5.0, sz / a)
    return solid


def sloped_neutral():
    """U: the leaning block (its x = 10 face leaning 10 degrees) with its y sides drafted 5
    degrees about the leaning face, pulled along that face's outward normal n0: the width
    in y at signed distance s from the face (negative inside) is 10 - 2 s tan 5."""
    t10 = tan(10)
    points = [(0.0, 0.0), (10.0, 0.0), (10 - 10 * t10, 10.0), (0.0, 10.0)]
    a, sx, sz, sxx, sxz, szz = polygon_moments(points)
    c, s = math.cos(math.radians(10)), math.sin(math.radians(10))
    # The width, w = 10 - 2 t5 ((x - 10) c + z s), integrated against 1, x, and z.
    w0 = 10 + 20 * t5 * c
    volume = w0 * a - 2 * t5 * (c * sx + s * sz)
    mx = w0 * sx - 2 * t5 * (c * sxx + s * sxz)
    mz = w0 * sz - 2 * t5 * (c * sxz + s * szz)
    widest = max(w0 - 2 * t5 * (c * x + s * z) for x, z in points)
    solid = Solid([volume], [0.0], [0.0], 0.0, 1.0,
                  (0.0, 5 - widest / 2, 0.0, 10.0, 5 + widest / 2, 10.0))
    solid.centre = (mx / volume, 5.0, mz / volume)
    return solid


def oblique():
    """R: the 10 cube's sides about xy pulled along (1, 0, 1)/sqrt 2, each face's outward
    normal n then meeting the pull at sin 5 (n . D = sin 5): the x = 0 side turned 50
    degrees off z, the x = 10 side 40 (both leaning towards +x), and each y side
    asin(sqrt 2 sin 5) in."""
    tilt = math.tan(math.asin(math.sqrt(2) * math.sin(math.radians(5))))
    return rectangle([0.0, tan(50)], [10.0, tan(40)], [0.0, tilt], [10.0, -tilt], 0.0, 10.0)


def rounded_rectangle():
    """H: a 10 square with r 2 corners (area A0, perimeter P0) shrinking by z tan 5 all
    round: A0 - P0 z t + pi z^2 t^2."""
    a0, p0 = 84 + 4 * math.pi, 24 + 4 * math.pi
    return centred([a0, -p0 * t5, math.pi * t5 ** 2])


def holed():
    """K: the 10 cube less a 4 square hole at (3, 3), its walls drafted 5 degrees about
    z = 0, so the hole widens upward: 4 + 2 z tan 5."""
    side = [4.0, 2 * t5]
    return centred(plus([100.0], times(side, side), -1))


def leaning(angle):
    """The block whose x = 10 face leans 10 degrees, that face at `angle` off z."""
    return x_side_drafted(tan(angle))


# Each probe built, by hand, and the faces it drafted where they're known by number.
BUILT = {
    "A": (sides_drafted(t5, 0), "1 2 3 4"),
    "Arev": (sides_drafted(-t5, 0), "1 2 3 4"),
    "B": (sides_drafted(t5, 10), "1 2 3 4"),
    "C": (sides_drafted(t5, 0, -5, 5), "1 2 3 4"),
    "P": (sides_drafted(t5, 20), "1 2 3 4"),
    "S": (x_side_drafted(t5, -5, 5), "2"),
    "F": (x_side_drafted(tan(10)), "2"),
    "D": (d_turned(), "6"),
    "E": (sides_drafted(-1.0, 0, 0, 1, 1), "1 2 3 4"),
    "G": (round_drafted(5, t5), "1"),
    "Grev": (round_drafted(5, -t5), "1"),
    "N": (round_drafted(5, t5), "1"),
    "T5": (leaning(5), None),
    "T15": (leaning(15), None),
    "H": (rounded_rectangle(), None),
    "K": (holed(), None),
    "L20": (sides_drafted(tan(20), 0), "1 2 3 4"),
    "L26": (sides_drafted(tan(26), 0), "1 2 3 4"),
    "M573": (x_side_drafted(tan(0.00573)), "2"),
    "M58": (x_side_drafted(tan(0.0058)), "2"),
    "R": (oblique(), "1 2 3 4"),
    "U": (sloped_neutral(), None),
}
# Built, but nothing drafted: every element its own image. M is under OCCT's floor; T2's
# face is at 10 degrees already.
UNCHANGED = {"M": x_side_drafted(0.0), "T2": leaning(10)}
# Built and reported done, but not valid: the top turned to meet the bottom at x = 10.
INVALID = {"D2": 500.0}
# Each refusal the note found: the step, the status, and the element OCCT blamed. I's is
# Face3, the fillet its side's tangent chain reached; L27's and L45's are Edge2.
REFUSED = {
    "E6": "draft: Add refused Face5: FaceRecomputation, problem Face5",
    "I": "draft: Add refused Face1: FaceRecomputation, problem Face3",
    "J": "draft: Add refused Face6: FaceRecomputation, problem Face6",
    "L27": "draft: Build refused: EdgeRecomputation, problem Edge2",
    "L45": "draft: Build refused: EdgeRecomputation, problem Edge2",
    "O": "draft: Add refused Face1: FaceRecomputation, problem Face1",
    "Q": "draft: Add refused Face3: FaceRecomputation, problem Face3",
}
# How many faces each tangent chain reaches: H's one side and the four fillets and
# three sides it reaches; K's four walls.
DRAFTED_COUNT = {"H": 8, "K": 4, "T5": 1, "T15": 1, "U": 2}

# The note's volumes by hand (sections 2 and 7.7), its formulas evaluated here, each worked
# another way: the solids above must give them to NOTE_AGREEMENT. The note prints some
# rounded otherwise in their last digits (A's 835.2283612755552, C's 1,002.5514220818518).
NOTE_AGREEMENT = 1e-9
NOTE_VOLUMES = {
    "A": 835.2283612755551, "Arev": 1185.1830153792512, "B": 1185.1830153792512,
    "C": 1002.5514220818508, "P": 1596.371799447366, "S": 1000.0, "F": 911.8365096457675,
    "D": 1500.0, "E": 13 / 3, "G": 655.9868209632814, "Grev": 930.8405635687136,
    "N": 655.9868209632814, "T5": 956.255668237038, "T15": 866.0254037844386,
    "H": 813.7220902599457, "K": 759.8033808518577, "L20": 448.69197337665423,
    "L26": 341.71226013381835, "M573": 999.9499963167636, "M58": 999.9493854515192,
    "R": 728.6697746191969, "U": 983.6967111461602,
}


def history(entry):
    """Each kind's images, F, E, and V, as lists of the result's numbers."""
    images = {}
    kind = None
    for word in entry["history"].split():
        if word.isalpha():
            kind = word
            images[kind] = []
        else:
            images[kind].append(int(word))
    return images


def one_to_one(entry):
    """Every element's image an element of its own, and every result element one's image."""
    counts = [int(n) for n in entry["counts"].split("/")]
    images = history(entry)
    return [sorted(images[k]) for k in "FEV"] == [list(range(1, n + 1)) for n in counts]


def measured(row, entry, solid, failures):
    """The entry's volume, centre, and box against the solid's by hand."""
    got = [number(entry, k) for k in ("volume", "cx", "cy", "cz")]
    want = [solid.volume, *solid.centre]
    box = [number(entry, k) for k in ("bx0", "by0", "bz0", "bx1", "by1", "bz1")]
    off = max(abs(a - b) for a, b in zip(got + box, want + list(solid.box)))
    if off > TOLERANCE:
        failures.append(
            f"{row}: volume and centre {got}, box {box}; by hand {want}, {list(solid.box)}"
        )


def main(path):
    run = json.load(open(path))
    failures = []
    for row, volume in NOTE_VOLUMES.items():
        if abs(BUILT[row][0].volume - volume) > NOTE_AGREEMENT:
            failures.append(f"{row}: its solid's volume {BUILT[row][0].volume!r}, the note's {volume!r}")
    rows = {}
    drafts = 0
    harder = harder_one_to_one = 0
    for key, entry in run.items():
        if not key.startswith("draft"):
            continue
        harder_kind = key.startswith("draft_occt_") or key.startswith("draft_hard")
        if key.startswith("draft_") and not harder_kind:
            rows[key[len("draft_"):]] = entry
        if "history" not in entry:
            continue
        if harder_kind:
            harder += 1
            harder_one_to_one += one_to_one(entry)
        else:
            drafts += 1
            if not one_to_one(entry):
                failures.append(f"{key}: its history isn't one to one: {entry['history']!r}, {entry['counts']}")
    expected = set(BUILT) | set(UNCHANGED) | set(INVALID) | set(REFUSED)
    if set(rows) != expected:
        failures.append(f"rows {sorted(rows)}, expected {sorted(expected)}")
    for row, (solid, drafted) in BUILT.items():
        e = rows.get(row, {})
        if "error" in e or "volume" not in e:
            failures.append(f"{row}: {e.get('error', 'missing')}, expected {solid.volume:.9f}")
            continue
        if e["valid"] != 1:
            failures.append(f"{row}: not valid")
        measured(row, e, solid, failures)
        if drafted is not None and e["drafted"] != drafted:
            failures.append(f"{row}: drafted {e['drafted']!r}, expected {drafted!r}")
        if row in DRAFTED_COUNT and len(e["drafted"].split()) != DRAFTED_COUNT[row]:
            failures.append(f"{row}: drafted {e['drafted']!r}, expected {DRAFTED_COUNT[row]} faces")
    for row, solid in UNCHANGED.items():
        e = rows.get(row, {})
        if "volume" not in e:
            failures.append(f"{row}: {e.get('error', 'missing')}")
            continue
        measured(row, e, solid, failures)
        images = history(e)
        identity = all(part == list(range(1, len(part) + 1)) for part in images.values())
        if e["drafted"] != "" or not identity:
            failures.append(f"{row}: drafted {e['drafted']!r}, history {e['history']!r}")
    for row, volume in INVALID.items():
        e = rows.get(row, {})
        if "volume" not in e or e["valid"] != 0 or abs(number(e, "volume") - volume) > TOLERANCE:
            failures.append(f"{row}: {e}, expected invalid, volume {volume}")
    for row, error in REFUSED.items():
        got = rows.get(row, {}).get("error", "")
        if got != error:
            failures.append(f"{row}: {got!r}, expected {error!r}")
    if failures:
        print("check-draft-hand: the draft probes differ from their values by hand:", file=sys.stderr)
        for f in failures:
            print("  " + f, file=sys.stderr)
        sys.exit(1)
    print(
        f"check-draft-hand: {len(rows)} draft probes agree with their values by hand, every one of"
        f" the {drafts} probes and random drafts built maps its elements one to one, and"
        f" {harder_one_to_one} of the {harder} drafts of OCCT's own tests and harder ones built do"
    )


if __name__ == "__main__":
    main(sys.argv[1])
