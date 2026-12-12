"""Check the stress test's draft probes (M6.14) against the port note's values by hand.

docs/ports/draft.md, section 2, works each probed draft's volume by hand; this script
works them again, from the geometry alone (no OCCT), and holds a stress run's entries
to them: each built draft's volume within 1e-6, its validity, the faces it drafted,
and each refusal's status and element.

Usage: python3 -I check-draft-hand.py <run.json>
"""

import json
import math
import struct
import sys

t5 = math.tan(math.radians(5))
# The leaning block's tan 10 degrees and its normal, as stress.cpp writes them.
T10 = 0.17632698070846498
COS10 = 0.984807753012208
SIN10 = 0.17364817766693033


def volume_of(entry):
    """The volume's exact bits, not the six digits printed beside them."""
    return struct.unpack(">d", bytes.fromhex(entry["volume"][0]))[0]


def integral(poly, lo, hi):
    """The integral of a polynomial (coefficients from the constant up) from lo to hi."""
    return sum(c * (hi ** (k + 1) - lo ** (k + 1)) / (k + 1) for k, c in enumerate(poly))


def times(p, q):
    out = [0.0] * (len(p) + len(q) - 1)
    for i, a in enumerate(p):
        for j, b in enumerate(q):
            out[i + j] += a * b
    return out


def square(p):
    return times(p, p)


def frustum(width, lean, lo, hi):
    """A square section `width` at z = 0 whose sides lean in by `lean` per unit z."""
    return integral(square([width, -2 * lean]), lo, hi)


def leaning_drafted(angle):
    """The block whose x = 10 face leans 10 degrees, that face at `angle` off the pull."""
    return 1000 - 500 * math.tan(math.radians(angle))


def sloped_neutral():
    """U: the leaning block's y sides drafted 5 degrees about its leaning face."""
    xz = [(0.0, 0.0), (10.0, 0.0), (10 - 10 * T10, 10.0), (0.0, 10.0)]
    area = cx = cz = 0.0
    for (x0, z0), (x1, z1) in zip(xz, xz[1:] + xz[:1]):
        cross = x0 * z1 - x1 * z0
        area += cross / 2
        cx += (x0 + x1) * cross / 6
        cz += (z0 + z1) * cross / 6
    cx /= area
    cz /= area
    norm = math.hypot(COS10, SIN10)
    s_bar = ((cx - 10) * COS10 + cz * SIN10) / norm
    return 10 * area - 2 * t5 * area * s_bar


def oblique():
    """R: the cube's sides about xy pulled along (1, 0, 1)/sqrt 2: the x sides turned to
    50 and 40 degrees off z, the y sides to asin(sqrt 2 sin 5)."""
    x_lean = math.tan(math.radians(50)) - math.tan(math.radians(40))
    y_tilt = math.asin(math.sqrt(2) * math.sin(math.radians(5)))
    return integral(times([10, -x_lean], [10, -2 * math.tan(y_tilt)]), 0, 10)


def rounded_rectangle():
    """H: a 10 square with r 2 corners shrinking by z tan 5 all round."""
    a0 = 84 + 4 * math.pi
    p0 = 24 + 4 * math.pi
    return 10 * a0 - 50 * p0 * t5 + (1000 / 3) * math.pi * t5 ** 2


BUILT = {
    "A": (frustum(10, t5, 0, 10), "1 2 3 4"),
    "Arev": (frustum(10, -t5, 0, 10), "1 2 3 4"),
    "B": (integral(square([10 + 20 * t5, -2 * t5]), 0, 10), "1 2 3 4"),
    "C": (frustum(10, t5, -5, 5), "1 2 3 4"),
    "P": (integral(square([10 + 40 * t5, -2 * t5]), 0, 10), "1 2 3 4"),
    "S": (1000.0, "2"),
    "F": (1000 - 500 * math.tan(math.radians(10)), "2"),
    "D": (1500.0, "6"),
    "E": (13 / 3, "1 2 3 4"),
    "G": (math.pi * (250 - 500 * t5 + 1000 * t5 ** 2 / 3), "1"),
    "Grev": (math.pi * (250 + 500 * t5 + 1000 * t5 ** 2 / 3), "1"),
    "N": (math.pi * (250 - 500 * t5 + 1000 * t5 ** 2 / 3), "1"),
    "T5": (leaning_drafted(5), None),
    "T15": (leaning_drafted(15), None),
    "H": (rounded_rectangle(), None),
    "K": (1000 - integral(square([4, 2 * t5]), 0, 10), None),
    "L20": (frustum(10, math.tan(math.radians(20)), 0, 10), "1 2 3 4"),
    "L26": (frustum(10, math.tan(math.radians(26)), 0, 10), "1 2 3 4"),
    "M573": (1000 - 500 * math.tan(math.radians(0.00573)), "2"),
    "M58": (1000 - 500 * math.tan(math.radians(0.0058)), "2"),
    "R": (oblique(), "1 2 3 4"),
    "U": (sloped_neutral(), None),
}
# Built, but nothing drafted: every element its own image.
UNCHANGED = {"M": 1000.0, "T2": 1000 - 500 * T10}
# Built and reported done, but not valid: the top turned to meet the bottom at x = 10.
INVALID = {"D2": 500.0}
REFUSED = {
    "E6": "draft: Add refused Face5: FaceRecomputation, problem Face5",
    "I": "draft: Add refused Face1: FaceRecomputation, problem Face",
    "J": "draft: Add refused Face6: FaceRecomputation, problem Face6",
    "L27": "draft: Build refused: EdgeRecomputation, problem Edge",
    "L45": "draft: Build refused: EdgeRecomputation, problem Edge",
    "O": "draft: Add refused Face1: FaceRecomputation, problem Face1",
    "Q": "draft: Add refused Face3: FaceRecomputation, problem Face3",
}
# How many faces each tangent chain reaches: H's one side and the four fillets and
# three sides it reaches; K's four walls.
DRAFTED_COUNT = {"H": 8, "K": 4, "T5": 1, "T15": 1, "U": 2}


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


def main(path):
    run = json.load(open(path))
    rows = {}
    failures = []
    drafts = 0
    for key, entry in run.items():
        parts = key.split("_kind11_")
        if len(parts) == 2:
            rows[parts[1]] = entry
        if ("_kind11" in key or "_kind12" in key) and "history" in entry:
            drafts += 1
            if not one_to_one(entry):
                failures.append(f"{key}: its history isn't one to one: {entry['history']!r}, {entry['counts']}")
    expected = set(BUILT) | set(UNCHANGED) | set(INVALID) | set(REFUSED)
    if set(rows) != expected:
        failures.append(f"rows {sorted(rows)}, expected {sorted(expected)}")
    for row, (volume, drafted) in BUILT.items():
        e = rows.get(row, {})
        if "error" in e or "volume" not in e:
            failures.append(f"{row}: {e.get('error', 'missing')}, expected {volume:.9f}")
            continue
        got = volume_of(e)
        if abs(got - volume) > 1e-6 or e["valid"] != 1:
            failures.append(f"{row}: volume {got!r} valid {e['valid']}, by hand {volume:.9f}")
        if drafted is not None and e["drafted"] != drafted:
            failures.append(f"{row}: drafted {e['drafted']!r}, expected {drafted!r}")
        if row in DRAFTED_COUNT and len(e["drafted"].split()) != DRAFTED_COUNT[row]:
            failures.append(f"{row}: drafted {e['drafted']!r}, expected {DRAFTED_COUNT[row]} faces")
    for row, volume in UNCHANGED.items():
        e = rows.get(row, {})
        if "volume" not in e:
            failures.append(f"{row}: {e.get('error', 'missing')}")
            continue
        images = history(e)
        identity = all(part == list(range(1, len(part) + 1)) for part in images.values())
        if abs(volume_of(e) - volume) > 1e-6 or e["drafted"] != "" or not identity:
            failures.append(f"{row}: volume {volume_of(e)!r}, drafted {e['drafted']!r}, history {e['history']!r}")
    for row, volume in INVALID.items():
        e = rows.get(row, {})
        if "volume" not in e or e["valid"] != 0 or abs(volume_of(e) - volume) > 1e-6:
            failures.append(f"{row}: {e}, expected invalid, volume {volume}")
    for row, prefix in REFUSED.items():
        error = rows.get(row, {}).get("error", "")
        if not error.startswith(prefix):
            failures.append(f"{row}: {error!r}, expected {prefix!r}")
    if failures:
        print("check-draft-hand: the draft probes differ from their values by hand:", file=sys.stderr)
        for f in failures:
            print("  " + f, file=sys.stderr)
        sys.exit(1)
    print(
        f"check-draft-hand: {len(rows)} draft probes agree with their values by hand, and every one of"
        f" the {drafts} drafts built maps its elements one to one"
    )


if __name__ == "__main__":
    main(sys.argv[1])
