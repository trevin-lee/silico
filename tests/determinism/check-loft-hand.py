"""Check the stress run's fixed lofts against their volumes worked by hand.

Usage: python3 -I check-loft-hand.py <run.json>

Each fixed loft (`loft_<row>`, tests/determinism/stress.cpp's kLoftRows and kLateLoftRows) is
built by the kernel's recipe (crates/silico-kernel/cpp/loft.h); its volume is checked here against a
value worked out without OCCT: a closed form, or for a ruled loft between parallel
sections the mixed-area rule below, integrated in this file. A smoothed loft of two
sections is the ruled one (OCCT rules a two-section loft), so it is held to the same value.
Three smoothed lofts have no closed form and are held to FreeCAD 1.1.3's volumes instead
(`FREECAD`). Each built row's end faces are held to their centres by hand, and every face
of its solid must be one of the makers' or an end face, as the kernel names them. Every
fixed row must be valid but those the recipe refuses, each by its own words, and every
random loft must be built and valid.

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
    # Closed with a hole: the same bands less the hole's, k R (s^2 - h^2) sin(360 / k) for
    # squares 10 with holes 5, and 16,000 pi less the bore r 5's 4,000 pi.
    "R4h": (6000, 1e-12),
    "R3h": (2250 * math.sqrt(3), 1e-12),
    "L10rh": (12000 * PI, 1e-6),
}
# Not by hand: FreeCAD 1.1.3's PartDesign Loft of the same circles, smoothed (S7s and S8s
# pin the maximum degree, 5: OCCT's default, 8, gives other volumes).
FREECAD = {"L5s": 4502.949484, "S7s": 4412.654897, "S8s": 5300.060161}
# Refused before OCCT, each by the recipe's own words.
MALFORMED = {
    "R4s": CLOSED_MUST_BE_RULED,
    "L10": CLOSED_MUST_BE_RULED,
    "M1": "a loft takes two sections or more",
    "M2": "a closed loft takes three sections or more",
    "M3": "section 0 is a point with no vertex",
    "M4": "section 1 is a point between two others",
    "M5": "section 0 is a point in a closed loft",
    "M6": "section 0 is a point with a hole",
    "M7": "section 0's outer loop isn't a closed wire",
    "M8": "section 1's outer loop has 1 edges, not 4",
    "M9": "section 1 has 0 holes, not 1",
    "M10": "section 0's hole isn't a closed wire",
    "M11": "section 1's hole has 1 edges, not 4",
    "M12": "every section is a point",
    "M13": "a point section with sections that have a hole",
    "M14": "section 2 has a loop of section 0's",
    "M15": "section 0's hole is its outer loop",
    "M16": "section 0's outer loop uses an edge twice",
    "M17": "section 0's outer loop isn't one loop",
    "M18": "section 1 has a loop of section 0's",
    "M19": "section 1 has a loop of section 0's",
    "M20": "section 1 has a loop of section 0's",
}
# Each refusal's error, whole: the recipe's, then OCCT's own, not done or without an end face.
REFUSED = {name: "loft: malformed: " + words for name, words in MALFORMED.items()}
REFUSED.update({
    "D1": "loft: not done, chain 0, status 0",
    "D2": "loft: not done, chain 0, status 0",
    # The hole's chain not done on its own, its outer loops' built: OCCT's failure is the
    # hole's, and the refusal names its chain.
    "D3": "loft: not done, chain 1, status 0",
    "E1": "loft: an end without its face, chain 0",
    "E2": "loft: an end without its face, chain 0",
    "E3": "loft: an end without its face, chain 1",
})

# Each built row's end faces' centres of mass, first and last (None where the loft has no
# face there: a point, or a closed loft), by symmetry or the area's moment.
ORIGIN = (0, 0, 0)
H2_X = -5 * 4 * PI / (400 - 4 * PI)  # the square 20 less the bore r 2 at x = 5
ENDS = {
    "L3r": (ORIGIN, (0, 0, 30)), "L3s": (ORIGIN, (0, 0, 30)), "L4s": (ORIGIN, (0, 0, 30)),
    "L5r": (ORIGIN, (0, 0, 20)), "L5s": (ORIGIN, (0, 0, 20)),
    "L6r": (ORIGIN, (0, 0, 20)), "L6s": (ORIGIN, (0, 0, 20)), "L6t39": (ORIGIN, (0, 0, 20)),
    "L6t40": (ORIGIN, (0, 0, 20)), "L6t45": (ORIGIN, (0, 0, 20)), "L7r": (ORIGIN, (0, 0, 20)),
    "L8r": (ORIGIN, None), "L8s": (ORIGIN, None), "P1": (None, ORIGIN), "P2": (ORIGIN, None),
    "L9r": (ORIGIN, (0, 0, 20)), "L9s": (ORIGIN, (0, 0, 20)), "H1": (ORIGIN, (0, 0, 30)),
    "H2": ((H2_X, 0, 0), (H2_X, 0, 40)), "L16": (ORIGIN, (30, 0, 20)),
    "L1r": ((0.5, 0.5, 0), (0.5, 0, 1.5)), "L1s": ((0.5, 0.5, 0), (0.5, 0, 1.5)),
    "R4r": (None, None), "R3r": (None, None), "L10r": (None, None),
    "R4h": (None, None), "R3h": (None, None), "L10rh": (None, None),
    "S7s": (ORIGIN, (0, 0, 30)), "S8s": (ORIGIN, (0, 0, 35)),
}



def hand_counts(sections, edges, ruled, hole_edges=0, points=0, closed=False, apex_edges=0):
    """Faces, edges, and vertices of a loft of `sections` (`points` of them points) whose
    loops have `edges` edges and holes `hole_edges`: OCCT rules two sections however it's
    asked, so each span is a wall for each edge and each section a loop; a smoothed one has
    a wall for each edge and only its end loops, one at each end that isn't a point (a
    smoothed loft is open, its points only at its ends: 2 - points). Each column is an edge,
    each wire end a face, and each point a vertex; `apex_edges`, OCCT's degenerate edges at
    a point, one for a cone and one for each column of a smoothed loft."""
    ruled = ruled or sections == 2
    spans = sections if closed else sections - 1
    wires = sections - points
    loops = wires if ruled else 2 - points
    faces = 0 if closed else 2 - points
    edge_total, vertices = apex_edges, points
    for e in (edges, hole_edges):
        faces += spans * e if ruled else e
        edge_total += loops * e + (spans * e if ruled else e)
        vertices += loops * e
    return f"{faces}/{edge_total}/{vertices}"


# Each built row's counts: the arguments to hand_counts.
COUNTS = {
    "L3r": (2, 4, True), "L3s": (2, 4, False),
    "L4s": (2, 1, False),
    "L5r": (3, 1, True), "L5s": (3, 1, False),
    # L6: five columns, the square's corners and the circle's vertex; turned 45, four.
    "L6r": (2, 5, True), "L6s": (2, 5, False), "L6t39": (2, 5, True), "L6t40": (2, 5, True),
    "L6t45": (2, 4, True),
    "L7r": (2, 4, True),
    # The cone's apex is a degenerate edge, as OCCT's own cones have; the pyramids' flat
    # triangles meet theirs at a vertex.
    "L8r": (2, 1, True, 0, 1, False, 1), "L8s": (2, 1, False, 0, 1, False, 1),
    "P1": (2, 4, True, 0, 1), "P2": (3, 4, True, 0, 1),
    "L9r": (2, 1, True, 1), "L9s": (2, 1, False, 1),
    "H1": (2, 4, True, 4), "H2": (3, 4, True, 1),
    "L16": (2, 4, True), "L1r": (2, 4, True), "L1s": (2, 4, False),
    "R4r": (4, 4, True, 0, 0, True), "R3r": (3, 4, True, 0, 0, True),
    "L10r": (4, 2, True, 0, 0, True),
    "R4h": (4, 4, True, 4, 0, True), "R3h": (3, 4, True, 4, 0, True),
    "L10rh": (4, 2, True, 2, 0, True),
    "S7s": (7, 1, False), "S8s": (8, 1, False),
}

def self_check():
    """hand_counts against lofts counted by hand, edge by edge, none of them a row of
    COUNTS, so a rule that's wrong for a case no row uses yet is caught here first."""
    # Two squares 10 and a point above them, smoothed: four walls, each through its column
    # from the first square to the point, and the first square's face, 5 faces; the first
    # square's loop's 4 edges, a side edge up each of the 4 columns, and OCCT's degenerate
    # edge at the point in each column (smoothed, it keeps one in every column), 12 edges;
    # the first square's 4 corners and the point, 5 vertices. The middle square is no loop
    # of the result: a smoothed loft passes through it.
    assert hand_counts(3, 4, False, 0, 1, False, 4) == "5/12/5", hand_counts(3, 4, False, 0, 1, False, 4)
    # A point, a square 10, and a point, smoothed: four walls and no end face, 4 faces; four
    # side edges, one up each column through the square's corners, and four degenerate edges
    # at each point, 12 edges; the two points, 2 vertices (the square's corners aren't
    # vertices of the result, as its loop isn't).
    assert hand_counts(3, 4, False, 0, 2, False, 8) == "4/12/2", hand_counts(3, 4, False, 0, 2, False, 8)
    # Three squares, smoothed: four walls and two end faces, 6; two end loops of 4 and 4
    # side edges, 12; two loops' 4 corners, 8.
    assert hand_counts(3, 4, False) == "6/12/8", hand_counts(3, 4, False)


def main(path):
    self_check()
    run = json.load(open(path))
    failures = []
    rows = {k[len("loft_"):]: v for k, v in run.items() if k.startswith("loft_")}
    randoms = {k: v for k, v in run.items() if k.startswith("loft") and not k.startswith("loft_")}
    expected = set(HAND) | set(FREECAD) | set(REFUSED)
    if set(ENDS) != set(HAND) | set(FREECAD) or set(COUNTS) != set(ENDS):
        failures.append("every built row needs its ends and its counts")
    if set(rows) != expected:
        failures.append(f"fixed lofts {sorted(rows)} aren't the rows checked here, {sorted(expected)}")
    for name, entry in sorted(rows.items()):
        if name in REFUSED:
            if entry.get("error") != REFUSED[name]:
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
        for which, want_end in zip(("first_end", "last_end"), ENDS[name]):
            got = entry[which]
            if (got is None) != (want_end is None) or (
                    got is not None and any(abs(as_double(g) - w) > 1e-9 for g, w in zip(got, want_end))):
                failures.append(f"loft_{name}: {which} {got}, by hand {want_end}")
        if entry["counts"] != hand_counts(*COUNTS[name]):
            failures.append(f"loft_{name}: counts {entry['counts']}, by hand {hand_counts(*COUNTS[name])}")
        if entry["foreign_faces"] != 0:
            failures.append(f"loft_{name}: {entry['foreign_faces']} faces from neither a maker nor an end")
    if {k: v for k, v in rows.get("L3r", {}).items() if k != "ruled"} != {
            k: v for k, v in rows.get("L3s", {}).items() if k != "ruled"}:
        failures.append("loft_L3r and loft_L3s differ: a two-section loft is ruled however it's asked for")
    if not randoms:
        failures.append("no random lofts")
    for name, entry in sorted(randoms.items()):
        if ("error" in entry or entry.get("valid") != 1 or as_double(entry["volume"][0]) <= 0
                or entry.get("foreign_faces") != 0):
            failures.append(f"{name}: not a valid solid: {entry}")
    if failures:
        print("lofts by hand: " + str(len(failures)) + " failed", file=sys.stderr)
        for f in failures:
            print("  " + f, file=sys.stderr)
        sys.exit(1)
    print(f"lofts by hand: {len(rows)} fixed lofts at their values, {len(randoms)} random lofts valid")


if __name__ == "__main__":
    main(sys.argv[1])
