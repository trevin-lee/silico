"""Check the stress run's fixed lofts against their volumes worked by hand.

Usage: python3 -I check-loft-hand.py <run.json>

Each fixed loft (`loft_<row>`, tests/determinism/stress.cpp's kLoftRows) is built by the
kernel's recipe (crates/silico-kernel/cpp/loft.h); its volume is checked here against a
value worked out without OCCT: a closed form, or for a ruled loft between parallel
sections the mixed-area rule below, integrated in this file. A smoothed loft of two
sections is the ruled one (OCCT rules a two-section loft), so it is held to the same value.
Every fixed row must be valid but those the recipe refuses, and every random loft must be
built and valid.

The mixed-area rule: a ruled loft between parallel sections a and b, h apart, matched point
for point, has at height t h the section (1 - t) a + t b, whose area is
(1 - t)^2 A(a) + t^2 A(b) + 2 t (1 - t) M(a, b), with M the mixed area
1/4 of the loop integral of (a_x db_y + b_x da_y - a_y db_x - b_y da_x); so its volume is
h (A(a) + A(b) + M(a, b)) / 3. OCCT rules each pair of matched edges over their own
parameters, each mapped linearly onto the other's: a line by its length, a circle by its
angle.
"""

import json
import math
import struct
import sys


def as_double(h):
    return struct.unpack(">d", bytes.fromhex(h))[0]


def gauss_legendre(n):
    """The n-point Gauss-Legendre nodes and weights on [0, 1], by Newton's method."""
    nodes = []
    for i in range(1, n + 1):
        x = math.cos(math.pi * (i - 0.25) / (n + 0.5))
        for _ in range(100):
            p0, p1 = 1.0, x
            for k in range(2, n + 1):
                p0, p1 = p1, ((2 * k - 1) * x * p1 - (k - 1) * p0) / k
            dp = n * (x * p1 - p0) / (x * x - 1)
            step = p1 / dp
            x -= step
            if abs(step) < 1e-16:
                break
        nodes.append(((1 - x) / 2, 1 / ((1 - x * x) * dp * dp)))
    return nodes


GAUSS = gauss_legendre(40)


def line(p, q):
    """A line from p to q, by its parameter in [0, 1]: a point and its derivative."""
    return lambda u: ((p[0] + u * (q[0] - p[0]), p[1] + u * (q[1] - p[1])), (q[0] - p[0], q[1] - p[1]))


def arc(r, a0, a1):
    """An arc of radius r about the origin, counter-clockwise from a0 to a1 (radians)."""
    d = a1 - a0
    return lambda u: ((r * math.cos(a0 + u * d), r * math.sin(a0 + u * d)),
                      (-r * d * math.sin(a0 + u * d), r * d * math.cos(a0 + u * d)))


def mixed_area(a, b):
    """M(a, b) for two loops given as matched lists of edges."""
    total = 0.0
    for ea, eb in zip(a, b):
        for u, w in GAUSS:
            (ax, ay), (dax, day) = ea(u)
            (bx, by), (dbx, dby) = eb(u)
            total += w * (ax * dby + bx * day - ay * dbx - by * dax) / 4
    return total


def ruled_volume(a, b, h):
    return h * (mixed_area(a, a) + mixed_area(b, b) + mixed_area(a, b)) / 3


def square_to_circle(turn_deg):
    """L6: the square 10 turned `turn_deg` to the circle r 5 20 above, cut at the circle's
    vertex (0) and the square's corners, as stress.cpp's turnedSquareToCircle and
    squareToCircle cut them."""
    corners = sorted(((turn_deg + 45 + 90 * k) % 360) for k in range(4))
    columns = sorted(set([0.0] + corners))
    r = 5 * math.sqrt(2)

    def on_square(deg):
        # Where the ray at `deg` meets the square's boundary.
        t = math.radians(deg - turn_deg)
        c, s = math.cos(t), math.sin(t)
        k = 5 / max(abs(c), abs(s))
        x, y = k * c, k * s
        tr = math.radians(turn_deg)
        return (x * math.cos(tr) - y * math.sin(tr), x * math.sin(tr) + y * math.cos(tr))

    assert all(abs(math.hypot(*on_square(c)) - r) < 1e-12 for c in corners)
    square, circle = [], []
    for i, c in enumerate(columns):
        n = columns[i + 1] if i + 1 < len(columns) else columns[0] + 360
        square.append(line(on_square(c), on_square(n % 360)))
        circle.append(arc(5, math.radians(c), math.radians(n)))
    return ruled_volume(square, circle, 20)


PI = math.pi
ROOT2 = math.sqrt(2)
CLOSED_MUST_BE_RULED = "a closed loft must be ruled"

# Each row: its volume by hand, and the relative tolerance the measure is held to (OCCT's
# volume measure integrates a curved face by Gauss points, so curved walls get 1e-6; flat
# walls are measured exactly but for rounding).
HAND = {
    "L3r": (7000, 1e-12),  # (h / 3)(A + B + sqrt(A B)) = 10 (100 + 400 + 200)
    "L3s": (7000, 1e-12),
    "L4s": (1750 * PI, 1e-6),  # 10 (25 pi + 100 pi + 50 pi)
    "L5r": (3500 * PI / 3, 1e-6),  # two frusta, 10/3 (25 + 100 + 50) pi each
    "L6r": ((20 / 3) * (100 + 25 * PI + 200 * ROOT2 / PI), 1e-6),
    "L6s": ((20 / 3) * (100 + 25 * PI + 200 * ROOT2 / PI), 1e-6),
    "L6t39": (square_to_circle(39), 1e-6),
    "L6t40": (square_to_circle(40), 1e-6),
    "L6t45": (square_to_circle(45), 1e-6),
    "L7r": ((1000 / 3) * (4 + ROOT2), 1e-12),
    "L8r": (125 * PI, 1e-6),  # a cone r 5, 15 high
    "L8s": (125 * PI, 1e-6),
    "P1": (500, 1e-12),  # a pyramid on the square 10, 15 high
    "P2": ((1000 / 3) * (4 + ROOT2) + 1000 / 3, 1e-12),
    "L9r": (2560 * PI, 1e-6),  # two cones' frusta: (20/3)(400 + 56.25 + 150 - 156.25 - 16 - 50) pi
    "L9s": (2560 * PI, 1e-6),
    "H1": (5440, 1e-12),
    "H2": (16000 - 160 * PI, 1e-6),
    "L16": (2000, 1e-12),
    "L1r": (1, 1e-12),
    "L1s": (1, 1e-12),
    # A ring of k squares of side s centred R from the axis, ruled: each span's section at
    # height z is the band between the chords of radius R - s/2 and R + s/2, of area
    # R s sin(360 / k), so the ring is k R s^2 sin(360 / k).
    "R4r": (8000, 1e-12),
    "R3r": (3000 * math.sqrt(3), 1e-12),
    # L10 ruled: each span the band of chords between quarter turns of a circle r 10 centred
    # 40 out, its section at each height (1/2)(rho_max^2 - rho_min^2), so the span is the
    # circle's integral of rho, 100 pi x 40; four spans.
    "L10r": (16000 * PI, 1e-6),
}
# Not by hand: FreeCAD 1.1.3's PartDesign Loft of the same circles, smoothed.
FREECAD = {"L5s": 4502.949484}
REFUSED = {"R4s": CLOSED_MUST_BE_RULED, "L10": CLOSED_MUST_BE_RULED}


def main(path):
    run = json.load(open(path))
    failures = []
    rows = {k[len("loft_"):]: v for k, v in run.items() if k.startswith("loft_")}
    randoms = {k: v for k, v in run.items() if k.startswith("loft") and not k.startswith("loft_")}
    expected = set(HAND) | set(FREECAD) | set(REFUSED)
    if set(rows) != expected:
        failures.append(f"fixed lofts {sorted(rows)} aren't the rows checked here, {sorted(expected)}")
    for name, entry in sorted(rows.items()):
        if name in REFUSED:
            if REFUSED[name] not in entry.get("error", ""):
                failures.append(f"loft_{name}: expected refused ({REFUSED[name]}), got {entry}")
            continue
        if "error" in entry:
            failures.append(f"loft_{name}: {entry['error']}")
            continue
        if entry["valid"] != 1:
            failures.append(f"loft_{name}: not valid")
        volume = as_double(entry["volume"][0])
        if name in HAND:
            want, tolerance = HAND[name]
        else:
            want, tolerance = FREECAD[name], 1e-9
        if abs(volume - want) > tolerance * abs(want):
            failures.append(f"loft_{name}: volume {volume!r}, by hand {want!r}")
    if {k: v for k, v in rows.get("L3r", {}).items() if k != "ruled"} != {
            k: v for k, v in rows.get("L3s", {}).items() if k != "ruled"}:
        failures.append("loft_L3r and loft_L3s differ: a two-section loft is ruled however it's asked for")
    if not randoms:
        failures.append("no random lofts")
    for name, entry in sorted(randoms.items()):
        if "error" in entry or entry.get("valid") != 1 or as_double(entry["volume"][0]) <= 0:
            failures.append(f"{name}: not a valid solid: {entry}")
    if failures:
        print("lofts by hand: " + str(len(failures)) + " failed", file=sys.stderr)
        for f in failures:
            print("  " + f, file=sys.stderr)
        sys.exit(1)
    print(f"lofts by hand: {len(rows)} fixed lofts at their values, {len(randoms)} random lofts valid")


if __name__ == "__main__":
    main(sys.argv[1])
