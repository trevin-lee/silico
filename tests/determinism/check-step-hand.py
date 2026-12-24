"""Check the stress run's STEP files against their values worked by hand.

Usage: python3 -I check-step-hand.py <run.json>

Each fixed file (`step_<row>`, tests/determinism/stress.cpp's kStepRows) is a shape OCCT
writes and the STEP worker's recipe reads (crates/silico-kernel/cpp/step_read.h). Its boxes,
cylinders, and ball have closed forms: the solids read back together must have their volume,
area, centre of mass, and box, their faces, edges, and vertices, and no more; each of the
file's solids that isn't one solid must be told, with what it came as; and each solid must be
the file's own, in the file's order. Every random file (`step000` on) of valid solids must give
back as many, valid, of the volume that was written.
"""

import json
import math
import struct
import sys

TOLERANCE = 1e-9
# How far healing may move a random solid's faces, in mm, on average over them: its volume may be
# from the one written by its area times this, a tenth of the kernel's tolerance (the farthest,
# 6.1e-9).
HEALED = 1e-8
# How many of the random files are of valid solids: the rest, OCCT's writer is given something
# invalid. One of these whose reading fails has no volume, and so isn't counted.
VALID = 32


def number(h):
    return struct.unpack(">d", bytes.fromhex(h))[0]


class Box:
    """A box from (x, y, z), a by b by c."""

    counts = (6, 12, 8)

    def __init__(self, x, y, z, a, b, c):
        self.volume = a * b * c
        self.area = 2 * (a * b + b * c + c * a)
        self.centre = (x + a / 2, y + b / 2, z + c / 2)
        self.lo, self.hi = (x, y, z), (x + a, y + b, z + c)


class Round:
    """A solid symmetric about its centre, given its values."""

    def __init__(self, volume, area, centre, lo, hi, counts):
        self.volume, self.area, self.centre = volume, area, centre
        self.lo, self.hi, self.counts = lo, hi, counts


class Less:
    """`whole` less `parts`, each wholly inside it (its area added) or, for a hole through
    it, given what the hole does to the area."""

    def __init__(self, whole, parts, area, counts):
        self.volume = whole.volume - sum(p.volume for p in parts)
        self.centre = tuple(
            (whole.volume * whole.centre[i] - sum(p.volume * p.centre[i] for p in parts)) / self.volume
            for i in range(3)
        )
        self.area, self.lo, self.hi, self.counts = area, whole.lo, whole.hi, counts


def cube_with_voids():
    whole = Box(0, 0, 0, 100, 100, 100)
    parts = [Box(10 + 30 * i, 10 + 30 * j, 10 + 30 * k, 5, 5, 5) for i in range(3) for j in range(3) for k in range(3)]
    return Less(whole, parts, whole.area + sum(p.area for p in parts), (6 * 28, 12 * 28, 8 * 28))


def drilled_plate():
    whole = Box(0, 0, 0, 60, 40, 10)
    holes = [
        Round(math.pi * 9 * 10, 0, (x, y, 5), None, None, None)
        for x, y in ((10, 10), (50, 30))
    ]
    # Each hole takes two discs and gives a wall; and a face, three edges (two rims and its
    # seam), and two vertices.
    return Less(whole, holes, whole.area + 2 * (2 * math.pi * 3 * 10 - 2 * math.pi * 9), (6 + 2, 12 + 6, 8 + 4))


PIN = Round(math.pi * 25 * 40, 2 * math.pi * 25 + 2 * math.pi * 5 * 40, (0, 0, 20), (-5, -5, 0), (5, 5, 40), (3, 3, 2))
BALL = Round(500 * math.pi / 3, 100 * math.pi, (0, 0, 0), (-5, -5, -5), (5, 5, 5), (1, 3, 2))
CUBE = Box(0, 0, 0, 10, 10, 10)
FAR = Box(100, 0, 0, 10, 10, 10)
PLAIN = Box(0, 0, 0, 10, 20, 30)
UNITS = [Box(2 * i, 0, 0, 1, 1, 1) for i in range(16)]

# Each row: the solids that must come back, which of the file's solids each place holds (a
# solid that isn't one keeps its place), what each that isn't one came as (solids, shells,
# faces, wires, edges, and vertices), and everything that came, a solid that isn't one
# counted as one, with what's in no solid.
ROWS = {
    "box": ([PLAIN], "1", "", "1/0/0/0/0/0"),
    "box_inch": ([PLAIN], "1", "", "1/0/0/0/0/0"),
    "box_metre": ([PLAIN], "1", "", "1/0/0/0/0/0"),
    "pin": ([PIN], "1", "", "1/0/0/0/0/0"),
    "ball": ([BALL], "1", "", "1/0/0/0/0/0"),
    "plate": ([drilled_plate()], "1", "", "1/0/0/0/0/0"),
    "three_solids": ([CUBE, Box(20, 0, 0, 20, 20, 20), Box(50, 0, 0, 30, 30, 30)], "1 2 3", "", "3/0/0/0/0/0"),
    # One solid of the file's, sixteen times.
    "doubling4": (UNITS, " ".join(["1"] * 16), "", "16/0/0/0/0/0"),
    "voids27": ([cube_with_voids()], "1", "", "1/0/0/0/0/0"),
    "voids27_turned": ([cube_with_voids()], "1", "", "1/0/0/0/0/0"),
    # Eight cubes called one.
    "checker_edges": ([FAR], "1 2", "8/0/0/0/0/0", "2/0/0/0/0/0"),
    # The cells come as shells and no solid: how many shells is OCCT's to say, not hand's.
    "cells_one_shell": ([FAR], "1 2", None, "2/0/0/0/0/0"),
    # The five faces left of the cube between are one shell.
    "open_between": ([CUBE, Box(40, 0, 0, 20, 20, 20)], "1 2 3", "0/1/0/0/0/0", "3/0/0/0/0/0"),
    # Of what's in no solid, STEP holds a face as a shell of one, and a wire as its four edges.
    "loose": ([CUBE], "1", "", "1/1/0/0/5/1"),
}


def main(path):
    run = json.load(open(path))
    wrong = []

    def check(name, what, got, want):
        ok = abs(got - want) <= TOLERANCE * max(1.0, abs(want)) if isinstance(want, float) else got == want
        if not ok:
            wrong.append(f"{name}: {what} is {got!r}, by hand {want!r}")

    for row, (solids, of, came_as, loose) in ROWS.items():
        name = f"step_{row}"
        entry = run.get(name)
        if entry is None or "volume" not in entry:
            wrong.append(f"{name}: {entry}")
            continue
        got = {k: number(v[0]) for k, v in entry.items() if isinstance(v, list)}
        volume = sum(s.volume for s in solids)
        check(name, "the volume", got["volume"], float(volume))
        check(name, "the area", got["area"], float(sum(s.area for s in solids)))
        for i, axis in enumerate("xyz"):
            check(name, f"the centre's {axis}", got[f"c{axis}"], float(sum(s.volume * s.centre[i] for s in solids) / volume))
            check(name, f"the box's low {axis}", got[f"b{axis}0"], float(min(s.lo[i] for s in solids)))
            check(name, f"the box's high {axis}", got[f"b{axis}1"], float(max(s.hi[i] for s in solids)))
        # A solid placed many times over shares its faces' geometry and nothing else.
        check(name, "the count of faces, edges, and vertices", entry["counts"], "/".join(str(sum(s.counts[i] for s in solids)) for i in range(3)))
        check(name, "the check of its validity", entry["valid"], 1)
        check(name, "the order of the file's solids", entry["of"], of)
        check(name, "what came", entry["loose"], loose)
        if came_as is not None:
            check(name, "what came as no solid", entry["came_as"], came_as)
        else:
            check(name, "how many solids came of what isn't one", entry["came_as"].split("/")[0], "0")

    random = {k: v for k, v in run.items() if k.startswith("step") and k[4:].isdigit()}
    read = 0
    for name, entry in random.items():
        if "volume" not in entry or not entry["written_valid"] or not entry["written_solids"]:
            continue
        read += 1
        check(name, "the count of its solids", entry["solids"], entry["written_solids"])
        check(name, "the check of its validity", entry["valid"], 1)
        got, want = number(entry["volume"][0]), number(entry["written"])
        if not abs(got - want) <= HEALED * number(entry["area"][0]):
            wrong.append(f"{name}: the volume is {got!r}, and {want!r} was written")
    if read != VALID:
        wrong.append(f"{read} of {len(random)} random files read as they were written, and {VALID} are of valid solids")

    if wrong:
        print("\n".join(wrong), file=sys.stderr)
        sys.exit(f"check-step-hand: {len(wrong)} values differ from those worked by hand")
    print(f"check-step-hand: {len(ROWS)} STEP files by hand, and {read} of {len(random)} random ones by the volume written")


if __name__ == "__main__":
    main(sys.argv[1])
