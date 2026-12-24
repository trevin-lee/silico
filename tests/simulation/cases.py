"""Cases with answers by hand: each a deck, and what reading its results should find.

`cases()` gives (name, mesh's size, deck, read), `read(run)` a list of
(what, value, answer, the largest relative error allowed, or of an answer of 0, the largest
miss).
"""

import math

from fea import Deck, Mesh, balance, doubles, num, read_dat, read_frd, read_frd_doubles, read_rout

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
    corner = mesh.at[tuple(2 * c for c in cells)]

    def read(run):
        found = read_frd(run.path(".frd"))[0]
        along, side = found["DISP"][corner][0], found["DISP"][corner][1]
        off = max(abs(s[0] - 100) for s in found["STRESS"].values())
        return [
            ("end's displacement", along, 100 * 100 / STEEL, 1e-5),
            ("side's displacement", side, -0.3 * 100 * 10 / STEEL, 1e-5),
            ("worst nodal stress", 100 + off, 100, ROUNDED),
        ]

    return static(deck, "*DLOAD", *pull), read


def cantilever(cells, poisson, kind="C3D10"):
    """A 100 x 10 x 10 cantilever, one end held whole, 1000 N shared over the other.

    Timoshenko's beam: the tip moves PL^3/3EI + PL/kGA, k = 5/6. The bending stress at x is
    P (L - x) c / I, exact where Saint-Venant's solution holds, so away from both ends; at the
    held end itself only with nu = 0, where the wall doesn't keep the section from thinning.
    """
    length, side, force = 100.0, 10.0, 1000.0
    mesh = Mesh(cells, lambda u, v, w: (length * u, side * v, side * w), kind)
    deck = Deck(mesh).material(STEEL, poisson).nodes("HELD", mesh.plane(0, 0)).add("*BOUNDARY", "HELD, 1, 3")
    down = [f"{n}, 3, {num(-f)}" for n, f in mesh.shared(mesh.plane(0, 1), force).items() if f]
    second = side**4 / 12
    shear = STEEL / (2 * (1 + poisson))
    tip = force * length**3 / (3 * STEEL * second) + force * length / (5 / 6 * shear * side**2)
    bending = lambda x: force * (length - x) * side / 2 / second
    nx, ny, nz = cells
    at_tip, at_middle = mesh.at[(2 * nx, ny, nz)], mesh.at[(nx, ny, 2 * nz)]
    # One depth from the wall, and at the wall.
    at_depth, at_wall = mesh.at[(2 * nx // 10, ny, 2 * nz)], mesh.at[(0, ny, 2 * nz)]

    def read(run, results=read_frd):
        found = results(run.path(".frd"))[0]
        stress = lambda n: found["STRESS"][n][0]
        missed = balance(text, found)
        # First-order tetrahedra are here to show how wrong they are: too stiff by 65% at first.
        loose = 0.8 if kind == "C3D4" else 0.2
        return [
            ("tip deflection", -found["DISP"][at_tip][2], tip, loose),
            ("stress at mid-length", stress(at_middle), bending(50), loose),
            ("stress one depth from the root", stress(at_depth), bending(10), loose),
            ("stress at the root" + (" (its peak: singular)" if poisson else ""), stress(at_wall), bending(0), 1.0 if poisson else loose),
            *((f"loads held, and {what}", by, 0, 1e-4) for what, by in missed.items()),
        ]

    text = static(deck, "*CLOAD", *down)
    return text, read


def in_full():
    """A cantilever's results as `*NODE OUTPUT, DOUBLE` writes them: the same bits as the
    restart file's, and in better balance than six digits can show."""
    deck, by_hand = cantilever((20, 2, 2), 0.3)
    deck = deck.replace("*STATIC", "*RESTART, WRITE\n*STATIC").replace("*NODE FILE", "*NODE OUTPUT, DOUBLE").replace("*EL FILE", "*ELEMENT OUTPUT, DOUBLE")

    def read(run):
        found, ended = read_frd_doubles(run.path(".frd"))
        held = doubles(read_rout(run.path(".rout"))[0])
        same = sum(held[4 * (n - 1) + 1 : 4 * n] == tuple(u) for n, u in found["DISP"].items())
        return [
            ("nodes whose displacement is the restart's", same, len(held) / 4, 0),
            # Movements, forces, stresses, and the estimate of their error ccx gives with them.
            ("results, and an end", len(found) + ended, 5, 0),
            *((f"loads held, and {what}, in full", by, 0, 1e-9) for what, by in balance(deck, found).items()),
            *by_hand(run, read_frd_doubles),
        ]

    return deck, read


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
            ("bore's displacement", (ux + uy) / math.sqrt(2), out, 0.2),
            ("hoop stress at the bore", hoop, p * (a * a + b * b) / (b * b - a * a), 0.2),
            ("radial stress at the bore", radial, -p, 0.5),
        ]

    return static(deck, "*DLOAD", *push), read


def timoshenko(young, poisson, density, length, side):
    """A clamped-free Timoshenko beam's first frequency in Hz, k = 5/6: the least at which the
    moment and shear at the free end can both be nothing, its four first-order equations
    stepped from the wall by their matrix exponential."""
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
        for start in ([0, 0, 1, 0], [0, 0, 0, 1]):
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

    low, high = 1.0, 1.0
    while free_end(low) * free_end(high) > 0:
        high *= 1.05
    for _ in range(80):
        middle = (low + high) / 2
        low, high = (middle, high) if free_end(low) * free_end(middle) > 0 else (low, middle)
    return (low + high) / 2


def ring(cells, poisson=0.3, kind="C3D10"):
    """The cantilever's first bending frequency, twice over, since its section is square."""
    density = 7.85e-9
    mesh = Mesh(cells, lambda u, v, w: (100 * u, 10 * v, 10 * w), kind)
    deck = Deck(mesh).material(STEEL, poisson, density).nodes("HELD", mesh.plane(0, 0)).add("*BOUNDARY", "HELD, 1, 3")
    deck.add("*STEP", "*FREQUENCY", "4", "*NODE FILE", "U", "*END STEP")
    answer = timoshenko(STEEL, poisson, density, 100.0, 10.0)

    def read(run):
        hertz = eigenvalues(run)
        return [("first frequency", hertz[0], answer, 0.2), ("second frequency", hertz[1], answer, 0.2)]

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
        return [("sigma_yy at D", read_frd(run.path(".frd"))[0]["STRESS"][d][1], -5.38, 0.5)]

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
        rows = [("largest rigid frequency", 1 + max(abs(h) for h in hertz[:3]), 1, 1.0)]
        for mode, answer in zip(range(3, 10), (45.897, 109.44, 109.44, 167.89, 193.59, 206.19, 206.19)):
            rows.append((f"mode {mode + 1}", hertz[mode], answer, 0.2))
        return rows

    return deck.text(), read


def cases():
    for kind in ("C3D4", "C3D10", "C3D8", "C3D20", "C3D20R"):
        yield (f"patch {kind}", "2x2x2", *patch(kind))
    for kind, cells in (("C3D10", (4, 1, 1)), ("C3D20R", (1, 1, 1))):
        yield (f"bar {kind}", "x".join(map(str, cells)), *bar(cells, kind))
    for poisson in (0.3, 0.0):
        for cells in ((10, 1, 1), (20, 2, 2), (40, 4, 4), (80, 8, 8)):
            yield (f"cantilever C3D10 nu={poisson}", "x".join(map(str, cells)), *cantilever(cells, poisson))
    yield ("results as doubles", "20x2x2", *in_full())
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
