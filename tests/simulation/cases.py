"""Cases with answers by hand: each a deck, and what reading its results should find. check.py holds
`ccx` alone to them. What a study run by Silico is held to is cases.json, which by_hand.py writes.

`cases()` gives (name, mesh's size, deck, read), `read(run)` a list of
(what, value, answer, the largest relative error allowed, or of an answer of 0, the largest
miss). A coarse mesh's error is its own, so what a mesh is allowed is what it was measured to
miss by (`MEASURED`) and a tenth more, and 0.02%, since those are to two places: an error that
shrank with the mesh has to go on doing so.
"""

import math

from fea import Deck, Mesh, balance, doubles, misses, num, read_dat, read_frd, read_frd_doubles, read_rout

STEEL = 210000.0
STRESS = ["*EL FILE", "S"]
# ccx carries stress from an element's integration points to its nodes by constants kept to
# three to five decimals (`extrapolate.f`), whose rows add up to 0.99996 in a brick (2.549 -
# 3 x 0.683 + 3 x 0.183 - 0.04904) and 0.99999 in a C3D10 (1.92705 - 3 x 0.30902), so an even
# stress comes out that much low at the nodes though the solve is exact. A C3D20's constants
# are for 27 points, and leave it a little further off.
ROUNDED = 1.3 * 4.1e-5
# How many integration points an element of each kind has.
POINTS = {"C3D4": 1, "C3D10": 4, "C3D8": 8, "C3D20": 27, "C3D20R": 8}


# How far each mesh's values were from their answers, in percent, in the order its case reads
# them (run 51674156077, conda-forge's build, and the bars under their own weight and ten times
# as long, 51704458497, the build from source; each build gives the same).
MEASURED = {
    "cantilever C3D10 nu=0.3": {"10x1x1": (2.44, 2.59, 0.37, 5.75), "20x2x2": (1.11, 0.83, 0.87, 2.24), "40x4x4": (0.81, 0.21, 0.43, 9.56), "80x8x8": (0.72, 0.05, 0.31, 24.70)},
    "cantilever C3D10 nu=0.0": {"10x1x1": (0.16, 2.48, 1.38, 1.90), "20x2x2": (0.02, 0.85, 0.48, 0.49), "40x4x4": (0.01, 0.22, 0.12, 1.79), "80x8x8": (0.00, 0.05, 0.03, 2.73)},
    "cantilever C3D4 nu=0.3": {"10x2x2": (64.87, 73.89, 72.04, 59.85), "40x4x4": (21.29, 30.84, 30.52, 12.40)},
    "results as doubles": {"20x2x2": (1.11, 0.83, 0.87, 2.24)},
    "cantilever, its own weight": {"20x2x2": (0.02, 1.61, 0.92, 0.90)},
    "cantilever, slender": {"100x2x2": (0.00, 0.18, 0.10, 0.08)},
    "the same, as doubles": {"100x2x2": (0.00, 0.18, 0.10, 0.08)},
    "cylinder C3D10": {"2x4x2": (0.24, 2.53, 5.33), "4x8x2": (0.05, 0.92, 1.85), "8x16x2": (0.01, 0.29, 0.55), "16x32x2": (0.00, 0.08, 0.15)},
    "cylinder C3D20R": {"2x4x2": (0.04, 1.70, 2.82), "4x8x2": (0.00, 0.79, 1.31), "8x16x2": (0.00, 0.27, 0.45), "16x32x2": (0.00, 0.08, 0.13)},
    "frequency C3D10": {"10x1x1": (1.53, 1.75), "20x2x2": (0.72, 0.76), "40x4x4": (0.53, 0.54)},
    "LE10 C3D10": {"3x4x2": (0.36,), "6x8x2": (1.96,), "12x16x4": (1.52,), "24x32x8": (0.78,)},
    "LE10 C3D20R": {"3x4x2": (1.64,), "6x8x2": (3.52,), "12x16x4": (1.64,), "24x32x8": (0.42,)},
    "FV52 C3D10": {"8x8x2": (3.91, 2.58, 2.16, 3.48, 0.03, 1.92, 1.66), "16x16x2": (5.24, 4.38, 4.33, 6.66, 0.00, 5.02, 4.69)},
}


def as_measured(name, size, read):
    """`read`, each row that names no allowance given its mesh's own."""
    def rows(run):
        errors = iter(MEASURED.get(name, {}).get(size, ()))
        return [(*row, 1.1 * next(errors) / 100 + 2e-4) if allowed is None else (*row, allowed) for *row, allowed in read(run)]
    return rows


def held(missed):
    """The rows for a `balance` from the text. In its six digits each force the supports hold is
    off by half a last digit at most, so their sum by that of all they hold."""
    hold = max(missed["supports hold"], 1.0)
    return [
        ("loads held, and free nodes miss by", missed["free nodes miss by"], 0, 5e-6),
        (f"supports miss by, holding {hold:.3g} loads", missed["supports miss by"], 0, 5e-6 * hold),
    ]


# docs/design/simulation.md, 7.4: how many times what rounding is worth in a force it may miss
# by, and how much of the load rounding may be worth over the whole part. What rounding is worth is
# worked out in each part. The 16 is a margin over that: the least power of two at least eight
# times the worst miss of a sound solve, which was 1.9 in the design's emulation of ccx.
MOST_MISS, MOST_ROUNDING = 16, 1e-3


def held_in_doubles(deck, found):
    """The rows for `misses`, with what they come to over the loads beside them."""
    missed, over = misses(deck, found), balance(deck, found)
    free, supports = over["free nodes miss by"], over["supports miss by"]
    return [
        (f"free nodes miss by {free:.1e} loads, in roundings", missed["free nodes", "RF"], 0, MOST_MISS),
        ("the same, by its movements", missed["free nodes", "movements"], 0, MOST_MISS),
        (f"supports miss by {supports:.1e} loads, in roundings", missed["supports", "RF"], 0, MOST_MISS),
        ("the same, by its movements", missed["supports", "movements"], 0, MOST_MISS),
        ("held nodes move by, in roundings", missed["held nodes", "movements"], 0, MOST_MISS),
        ("what rounding is worth, over the load", missed["rounding"], 0, MOST_ROUNDING),
    ]


def refused(what, deck, found):
    """The row for results that aren't what `deck` asked for: 1 if their balance refuses them."""
    missed = misses(deck, found)
    worst = max(missed["free nodes", "movements"], missed["supports", "movements"])
    return (f"{what} is refused: {worst:.0f} roundings", int(worst > MOST_MISS), 1, 0)


def static(deck, *cards):
    return deck.add("*STEP", "*STATIC", *cards, "*NODE FILE", "U, RF", *STRESS, "*END STEP").text()


def patch(kind):
    """The patch test: every node on a distorted block's outside moved as a linear field would
    move it, so every element is strained alike and every stress is the same.

    The field and the material are MacNeal and Harder's (Finite Elements in Analysis and
    Design 1, 1985): E = 1e6, nu = 0.25, every direct strain and engineering shear strain
    0.001. By Hooke's law, E/((1+nu)(1-2nu)) (1-nu + 2nu) 0.001 = 2000 and G 0.001 = 400.
    """
    bent = lambda t, a, b, c: t + 0.13 * math.sin(math.pi * t) * math.sin(math.pi * (a + 0.31 * b)) * (0.4 + c)
    # Straight edges, each corner off its grid's place, the outside's kept on its face.
    place = lambda u, v, w: (bent(u, v, w, 0.2), bent(v, w, u, 0.5), bent(w, u, v, 0.7))
    mesh = Mesh((2, 2, 2), place, kind, straight=True)
    outside = {n for axis in range(3) for end in range(2) for n in mesh.plane(axis, end)}
    deck = Deck(mesh).material(1e6, 0.25)
    moves = []
    for n in sorted(outside):
        x, y, z = mesh.xyz[n]
        for axis, by in enumerate((2 * x + y + z, x + 2 * y + z, x + y + 2 * z), 1):
            moves.append(f"{n}, {axis}, {axis}, {num(by * 0.0005)}")

    def read(run):
        found = read_frd(run.path(".frd"))[0]
        off = max(abs(value - answer) for s in found["STRESS"].values() for value, answer in zip(s, [2000] * 3 + [400] * 3))
        inside = [n for n in mesh.xyz if n not in outside]
        astray = max(
            abs(found["DISP"][n][axis] - 0.0005 * (sum(mesh.xyz[n]) + mesh.xyz[n][axis])) for n in inside for axis in range(3)
        )
        # Its own points' stresses, by *EL PRINT: xx, yy, zz, xy, xz, yz, where the .frd has yz before xz.
        inner = [row[2:] for row in read_dat(run.path(".dat")) if len(row) == 8]
        adrift = max(abs(value - answer) for s in inner for value, answer in zip(s, [2000] * 3 + [400] * 3))
        return [
            ("worst nodal stress", 2000 + off, 2000, ROUNDED),
            ("worst stress at an integration point", 2000 + adrift, 2000, 1e-6),
            ("integration points", len(inner), len(mesh.elements) * POINTS[kind], 0),
            ("worst inside displacement", 0.002 + astray, 0.002, 1e-5),
        ]

    return static(deck, "*BOUNDARY", *moves, "*EL PRINT, ELSET=EALL, GLOBAL=YES", "S"), read


def bar(cells, kind):
    """A 100 x 10 x 10 bar pulled at 100 MPa: sigma = 100, u = sigma L / E = 1/21 mm, and
    its side drawn in by nu sigma h / E = 1/700 mm."""
    mesh = Mesh(cells, lambda u, v, w: (100 * u, 10 * v, 10 * w), kind)
    deck = Deck(mesh).material(STEEL, 0.3)
    deck.nodes("X0", mesh.plane(0, 0)).nodes("Y0", mesh.plane(1, 0)).nodes("Z0", mesh.plane(2, 0))
    deck.add("*BOUNDARY", "X0, 1, 1", "Y0, 2, 2", "Z0, 3, 3")
    pull = [f"{element}, P{face}, -100." for element, face, _ in mesh.faces(mesh.plane(0, 1))]
    # What that pressure comes to at each node, which RF should give back.
    by_node = {n: (f, 0.0, 0.0) for n, f in mesh.shared(mesh.plane(0, 1), 100.0 * 10 * 10).items()} if kind == "C3D10" else None
    corner = mesh.at[tuple(2 * c for c in cells)]

    def read(run):
        found = read_frd(run.path(".frd"))[0]
        along, side = found["DISP"][corner][0], found["DISP"][corner][1]
        off = max(abs(s[0] - 100) for s in found["STRESS"].values())
        return [
            ("end's displacement", along, 100 * 100 / STEEL, 1e-5),
            ("side's displacement", side, -0.3 * 100 * 10 / STEEL, 1e-5),
            ("worst nodal stress", 100 + off, 100, ROUNDED),
            *(held(balance(text, found, by_node)) if by_node else []),
        ]

    text = static(deck, "*DLOAD", *pull)
    return text, read


def cantilever(cells, poisson, kind="C3D10", length=100.0, weight=False):
    """A 100 x 10 x 10 cantilever, or another `length`, one end held whole, 1000 N shared over
    the other; or nothing but its own `weight`, by *DLOAD.

    Timoshenko's beam: the tip moves PL^3/3EI + PL/kGA, k = 5/6, and under a load q along it,
    qL^4/8EI + qL^2/2kGA. The bending stress at x is P (L - x) c / I, or q (L - x)^2 c / 2I,
    exact where Saint-Venant's solution holds, so away from both ends; at the held end itself
    only with nu = 0, where the wall doesn't keep the section from thinning.
    """
    side, force, density, gravity = 10.0, 1000.0, 7.85e-9, 9810.0
    mesh = Mesh(cells, lambda u, v, w: (length * u, side * v, side * w), kind)
    deck = Deck(mesh).material(STEEL, poisson, density if weight else None)
    deck.nodes("HELD", mesh.plane(0, 0)).add("*BOUNDARY", "HELD, 1, 3")
    second = side**4 / 12
    shear = STEEL / (2 * (1 + poisson))
    if weight:
        q = density * gravity * side**2
        down, by_node = ["*DLOAD", f"EALL, GRAV, {num(gravity)}, 0., 0., -1."], {n: (0.0, 0.0, -f) for n, f in mesh.weighed(density * gravity).items()}
        tip = q * length**4 / (8 * STEEL * second) + q * length**2 / (2 * 5 / 6 * shear * side**2)
        bending = lambda x: q * (length - x) ** 2 / 2 * side / 2 / second
    else:
        down, by_node = ["*CLOAD", *(f"{n}, 3, {num(-f)}" for n, f in mesh.shared(mesh.plane(0, 1), force).items() if f)], None
        tip = force * length**3 / (3 * STEEL * second) + force * length / (5 / 6 * shear * side**2)
        bending = lambda x: force * (length - x) * side / 2 / second
    nx, ny, nz = cells
    at_tip, at_middle = mesh.at[(2 * nx, ny, nz)], mesh.at[(nx, ny, 2 * nz)]
    # One depth from the wall, and at the wall.
    at_depth, at_wall = mesh.at[(round(2 * nx * side / length), ny, 2 * nz)], mesh.at[(0, ny, 2 * nz)]

    def read(run, results=read_frd, judged=lambda found: held(balance(text, found, by_node))):
        found = results(run.path(".frd"))[0]
        stress = lambda n: found["STRESS"][n][0]
        return [
            ("tip deflection", -found["DISP"][at_tip][2], tip, None),
            ("stress at mid-length", stress(at_middle), bending(length / 2), None),
            ("stress one depth from the root", stress(at_depth), bending(side), None),
            ("stress at the root" + (" (its peak: singular)" if poisson else ""), stress(at_wall), bending(0), None),
            *judged(found),
        ]

    text = static(deck, *down)
    return text, read


def doubled(deck):
    """A static deck that asks for its results in doubles, and its restart file."""
    deck = deck.replace("*STATIC", "*RESTART, WRITE\n*STATIC").replace("*NODE FILE", "*NODE OUTPUT, DOUBLE")
    return deck.replace("*EL FILE", "*ELEMENT OUTPUT, DOUBLE")


def in_full(deck, by_hand):
    """A static case's results as `*NODE OUTPUT, DOUBLE` writes them: the same bits as the
    restart file's, and balanced to what rounding is worth in that part. And the same results
    with the node that moves furthest a 10^12th further on aren't."""
    deck = doubled(deck)

    def judged(found):
        moves = found["DISP"]
        furthest = max(moves, key=lambda n: math.hypot(*moves[n]))
        astray = {**found, "DISP": {**moves, furthest: [move * (1 + 1e-12) for move in moves[furthest]]}}
        return [*held_in_doubles(deck, found), refused("one movement 1e-12 out", deck, astray)]

    def read(run):
        found, ended = read_frd_doubles(run.path(".frd"))
        held = doubles(read_rout(run.path(".rout"))[0])
        same = sum(held[4 * (n - 1) + 1 : 4 * n] == tuple(u) for n, u in found["DISP"].items())
        return [
            ("nodes whose displacement is the restart's", same, len(held) / 4, 0),
            # Movements, forces, stresses, and the estimate of their error ccx gives with them.
            ("results, and an end", len(found) + ended, 5, 0),
            *by_hand(run, read_frd_doubles, judged),
        ]

    return deck, read


def solved_wrong(deck, card, by):
    """`deck` with the numbers under `card`, its loads or its modulus, `by` too great, solved
    as it is and judged as an answer to `deck`. ccx balances what it solved, so by its own
    forces a wrong modulus can't show at all: by the movements it does."""
    deck, place = doubled(deck), {"*CLOAD": 2, "*ELASTIC": 0}[card]
    lines, under = [], ""
    for line in deck.splitlines():
        if line.startswith("*"):
            under = line
        elif under == card:
            fields = line.split(", ")
            fields[place] = num(float(fields[place]) * (1 + by))
            line = ", ".join(fields)
        lines.append(line)

    def read(run):
        what = {"*CLOAD": "a load", "*ELASTIC": "a modulus"}[card]
        return [refused(f"{what} {by:.0e} out", deck, read_frd_doubles(run.path(".frd"))[0])]

    return "\n".join(lines) + "\n", read


def slider():
    """A block turned 30 degrees about y and pushed straight down by 1000 N, standing on a slope
    that holds it square to itself alone, against a stop that does the same. By statics the
    slope pushes back with 1000 cos 30 and the stop with 1000 sin 30, whatever the block does.
    The supports are in a system of the slope's (*TRANSFORM), and so then are the loads on
    their nodes. RF comes back in the global system in the .frd, and in the nodes' own in the
    .dat."""
    c, s = math.cos(math.radians(30)), math.sin(math.radians(30))
    own = lambda f: (f[0] * c - f[2] * s, f[1], f[0] * s + f[2] * c)
    mesh = Mesh((3, 3, 3), lambda u, v, w: (10 * (c * u + s * w), 10 * v, 10 * (c * w - s * u)), "C3D10")
    slope, stop, side = mesh.plane(2, 0), mesh.plane(0, 1), mesh.plane(1, 0)
    turned = {*slope, *stop}
    loads = {n: (0.0, 0.0, -f) for n, f in mesh.shared(mesh.plane(2, 1), 1000.0).items() if f}
    deck = Deck(mesh).material(STEEL, 0.3)
    deck.nodes("SLOPE", slope).nodes("STOP", stop).nodes("SIDE", side).nodes("TURNED", turned)
    deck.add("*TRANSFORM, NSET=TURNED, TYPE=R", f"{num(c)}, 0, {num(-s)}, 0, 1, 0")
    deck.add("*BOUNDARY", "SLOPE, 3, 3", "STOP, 1, 1", "SIDE, 2, 2")
    push = [f"{n}, {axis}, {num(v)}" for n, f in loads.items() for axis, v in enumerate(own(f) if n in turned else f, 1) if v]

    def read(run):
        found = read_frd(run.path(".frd"))[0]["FORC"]
        with open(run.path(".dat")) as f:
            local = {int(row[0]): [float(v) for v in row[1:4]] for row in map(str.split, f) if row[-1:] == ["L"]}
        none = (0.0, 0.0, 0.0)
        rows = []
        for where, forces in ((".frd", {n: own(found[n]) for n in turned}), (".dat", local)):
            back = [sum(forces[n][axis] - own(loads.get(n, none))[axis] for n in turned) for axis in range(3)]
            rows += [(f"the slope's push, by the {where}", back[2], 1000 * c, 1e-5), (f"the stop's, by the {where}", -back[0], 1000 * s, 1e-5)]
        free = max(abs(f[axis] - loads.get(n, none)[axis]) for n, f in found.items() if n not in turned for axis in range(3) if axis != 1 or n not in side)
        return [*rows, ("the largest miss at a free node", free / 1000, 0, 1e-6)]

    return static(deck, "*CLOAD", *push, "*NODE PRINT, NSET=TURNED", "RF"), read


def cylinder(cells, kind):
    """Lame's thick cylinder: radii 10 and 20, 100 MPa inside, held flat at both ends (plane
    strain), a quarter of it. At the bore, hoop stress p (a^2 + b^2)/(b^2 - a^2), radial -p,
    and u = p a^2/(b^2 - a^2) (1 + nu)/E ((1 - 2 nu) a + b^2/a)."""
    a, b, p, nu = 10.0, 20.0, 100.0, 0.3
    turn = lambda v: (0.0, 1.0) if v == 1 else (math.cos(v * math.pi / 2), math.sin(v * math.pi / 2))
    place = lambda u, v, w: tuple((a + (b - a) * u) * t for t in turn(v)) + (5 * w,)
    mesh = Mesh(cells, place, kind)
    deck = Deck(mesh).material(STEEL, nu)
    deck.nodes("Y0", mesh.plane(1, 0)).nodes("X0", mesh.plane(1, 1)).nodes("Z0", mesh.plane(2, 0) + mesh.plane(2, 1))
    deck.add("*BOUNDARY", "X0, 1, 1", "Y0, 2, 2", "Z0, 3, 3")
    push = [f"{element}, P{face}, {num(p)}" for element, face, _ in mesh.faces(mesh.plane(0, 0))]
    # At 45 degrees, away from the cut faces, halfway through: a corner of the grid while its
    # counts around and through are even.
    bore = mesh.at[(0, cells[1], cells[2])]

    def read(run):
        found = read_frd(run.path(".frd"))[0]
        xx, yy, _, xy = found["STRESS"][bore][:4]
        ux, uy, _ = found["DISP"][bore]
        hoop, radial = (xx + yy) / 2 - xy, (xx + yy) / 2 + xy
        out = p * a * a / (b * b - a * a) * (1 + nu) / STEEL * ((1 - 2 * nu) * a + b * b / a)
        return [
            ("bore's displacement", (ux + uy) / math.sqrt(2), out, None),
            ("hoop stress at the bore", hoop, p * (a * a + b * b) / (b * b - a * a), None),
            ("radial stress at the bore", radial, -p, None),
        ]

    return static(deck, "*DLOAD", *push), read


def timoshenko(young, poisson, density, length, side, free=False, count=1):
    """A Timoshenko beam's first `count` frequencies in Hz, k = 5/6, clamped at one end or
    `free` at both: those at which the moment and shear at its far end can both be nothing, its
    four first-order equations stepped from the near one by their matrix exponential."""
    area, second = side**2, side**4 / 12
    bend, shear = young * second, 5 / 6 * young / (2 * (1 + poisson)) * area

    def free_end(hertz):
        w2 = (2 * math.pi * hertz) ** 2
        # d/dx of (w, psi, M, Q): w' = psi + Q/S, psi' = M/B, M' = -rho I w2 psi - Q, Q' = -rho A w2 w.
        rows = [
            [0, 1, 0, 1 / shear], [0, 0, 1 / bend, 0],
            [0, -density * second * w2, 0, -1], [-density * area * w2, 0, 0, 0],
        ]
        ends = []
        for start in ([1, 0, 0, 0], [0, 1, 0, 0]) if free else ([0, 0, 1, 0], [0, 0, 0, 1]):
            state, steps = list(map(float, start)), 50
            for _ in range(steps):
                term, total = state, state
                for power in range(1, 20):
                    term = [sum(r * t for r, t in zip(row, term)) * length / steps / power for row in rows]
                    total = [s + t for s, t in zip(total, term)]
                state = total
            ends.append(state)
        (_, _, m1, q1), (_, _, m2, q2) = ends
        return m1 * q2 - m2 * q1

    found, low = [], 1.0
    while len(found) < count:
        high = low * 1.05
        if free_end(low) * free_end(high) <= 0:
            under, over = low, high
            for _ in range(80):
                middle = (under + over) / 2
                under, over = (middle, over) if free_end(under) * free_end(middle) > 0 else (under, middle)
            found.append((under + over) / 2)
        low = high
    return found


def ring(cells, poisson=0.3, kind="C3D10"):
    """The cantilever's first bending frequency, twice over, since its section is square."""
    density = 7.85e-9
    mesh = Mesh(cells, lambda u, v, w: (100 * u, 10 * v, 10 * w), kind)
    deck = Deck(mesh).material(STEEL, poisson, density).nodes("HELD", mesh.plane(0, 0)).add("*BOUNDARY", "HELD, 1, 3")
    deck.add("*STEP", "*FREQUENCY", "4", "*NODE FILE", "U", "*END STEP")
    (answer,) = timoshenko(STEEL, poisson, density, 100.0, 10.0)

    def read(run):
        hertz = eigenvalues(run)
        return [("first frequency", hertz[0], answer, None), ("second frequency", hertz[1], answer, None)]

    return deck.text(), read


def eigenvalues(run):
    """The modes' frequencies in Hz: `mode, eigenvalue, rad/time, cycles/time, imaginary`."""
    return [row[3] for row in read_dat(run.path(".dat")) if len(row) == 5 and row[0] == int(row[0]) and row[1] == row[1]]


def le10(cells, kind):
    """NAFEMS LE10, a thick elliptic plate under pressure (The Standard NAFEMS Benchmarks,
    1990): a quarter of it, between the ellipses (2, 1) and (3.25, 2.75), 0.6 thick, in metres
    and MPa, 1 MPa on top. At D, the inner ellipse's end on top, sigma_yy = -5.38 MPa.

    Held: the symmetry faces; the outer edge in x and y, and in z along its middle.
    """

    def place(u, v, w):
        angle = math.pi / 2 * v
        c, s = (0.0, 1.0) if v == 1 else (math.cos(angle), math.sin(angle))
        inner, outer = (2.0 * c, 1.0 * s), (3.25 * c, 2.75 * s)
        return tuple(p + (q - p) * u for p, q in zip(inner, outer)) + (0.6 * w,)

    mesh = Mesh(cells, place, kind)
    deck = Deck(mesh).material(STEEL, 0.3)
    nx, _, nz = cells
    middle = [n for g, n in mesh.at.items() if g[0] == 2 * nx and g[2] == nz]
    deck.nodes("Y0", mesh.plane(1, 0)).nodes("X0", mesh.plane(1, 1)).nodes("RIM", mesh.plane(0, 1)).nodes("MIDDLE", middle)
    deck.add("*BOUNDARY", "X0, 1, 1", "Y0, 2, 2", "RIM, 1, 2", "MIDDLE, 3, 3")
    push = [f"{element}, P{face}, 1." for element, face, _ in mesh.faces(mesh.plane(2, 1))]
    d = mesh.at[(0, 0, 2 * nz)]

    def read(run):
        return [("sigma_yy at D", read_frd(run.path(".frd"))[0]["STRESS"][d][1], -5.38, None)]

    return static(deck, "*DLOAD", *push), read


def fv52(cells, kind):
    """NAFEMS FV52, a simply supported solid square plate, 10 x 10 x 1 m, E = 200 GPa, nu = 0.3,
    8000 kg/m3, its lower edges held in z alone: three rigid motions in its plane at nothing,
    then 45.897, 109.44 twice, 167.89, 193.59, and 206.19 twice (Selected Benchmarks for
    Natural Frequency Analysis, 1987)."""
    mesh = Mesh(cells, lambda u, v, w: (10 * u, 10 * v, w - 0.5), kind)
    deck = Deck(mesh).material(200e9, 0.3, 8000.0)
    low = set(mesh.plane(2, 0))
    sides = {n for axis in range(2) for end in range(2) for n in mesh.plane(axis, end)}
    deck.nodes("EDGES", low & sides).add("*BOUNDARY", "EDGES, 3, 3")
    deck.add("*STEP", "*FREQUENCY", "10", "*NODE FILE", "U", "*END STEP")

    def read(run):
        hertz = eigenvalues(run)
        rows = [("largest rigid frequency", max(abs(h) for h in hertz[:3]), 0, 1e-3)]
        for mode, answer in zip(range(3, 10), (45.897, 109.44, 109.44, 167.89, 193.59, 206.19, 206.19)):
            rows.append((f"mode {mode + 1}", hertz[mode], answer, None))
        return rows

    return deck.text(), read


def cases():
    for name, size, deck, read in every():
        yield name, size, deck, as_measured(name, size, read)


def every():
    for kind in ("C3D4", "C3D10", "C3D8", "C3D20", "C3D20R"):
        yield (f"patch {kind}", "2x2x2", *patch(kind))
    for kind, cells in (("C3D10", (4, 1, 1)), ("C3D20R", (1, 1, 1))):
        yield (f"bar {kind}", "x".join(map(str, cells)), *bar(cells, kind))
    for poisson in (0.3, 0.0):
        for cells in ((10, 1, 1), (20, 2, 2), (40, 4, 4), (80, 8, 8)):
            yield (f"cantilever C3D10 nu={poisson}", "x".join(map(str, cells)), *cantilever(cells, poisson))
    stout = cantilever((20, 2, 2), 0.3)
    yield ("results as doubles", "20x2x2", *in_full(*stout))
    for card in ("*CLOAD", "*ELASTIC"):
        yield ("results of another deck", "20x2x2", *solved_wrong(stout[0], card, 1e-8))
    yield ("cantilever, its own weight", "20x2x2", *cantilever((20, 2, 2), 0.0, weight=True))
    slender = cantilever((100, 2, 2), 0.0, length=1000.0)
    yield ("cantilever, slender", "100x2x2", *slender)
    yield ("the same, as doubles", "100x2x2", *in_full(*slender))
    for card in ("*CLOAD", "*ELASTIC"):
        yield ("slender, of another deck", "100x2x2", *solved_wrong(slender[0], card, 1e-5))
    yield ("block on a slope", "3x3x3", *slider())
    for cells in ((10, 2, 2), (40, 4, 4)):
        yield ("cantilever C3D4 nu=0.3", "x".join(map(str, cells)), *cantilever(cells, 0.3, "C3D4"))
    for kind in ("C3D10", "C3D20R"):
        for cells in ((2, 4, 2), (4, 8, 2), (8, 16, 2), (16, 32, 2)):
            yield (f"cylinder {kind}", "x".join(map(str, cells)), *cylinder(cells, kind))
    for cells in ((10, 1, 1), (20, 2, 2), (40, 4, 4)):
        yield ("frequency C3D10", "x".join(map(str, cells)), *ring(cells))
    for kind in ("C3D10", "C3D20R"):
        for cells in ((3, 4, 2), (6, 8, 2), (12, 16, 4), (24, 32, 8)):
            yield (f"LE10 {kind}", "x".join(map(str, cells)), *le10(cells, kind))
    for cells in ((8, 8, 2), (16, 16, 2)):
        yield ("FV52 C3D10", "x".join(map(str, cells)), *fv52(cells, "C3D10"))
