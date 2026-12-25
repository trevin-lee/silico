"""The answers by hand that Silico's simulation is judged against (docs/design/simulation.md,
sections 16.1 and 16.4), each worked from its formula, and `cases.json`, the file that holds them.

`python3 by_hand.py` works every value again and exits 1 if `cases.json` isn't what comes out;
`python3 by_hand.py --write` writes it. The standard library alone, and decimals of 50 digits: no
mesh, no solver, and no number copied from the design, whose values these were compared with after.

Lengths are in mm, forces in N, stresses in MPa, moments in N m, and frequencies in Hz.
"""

import json
import os
import sys
from decimal import Decimal, getcontext

getcontext().prec = 50
D = Decimal
HERE = os.path.dirname(os.path.abspath(__file__))
FILE = os.path.join(HERE, "cases.json")

STEEL = {"density": 7850, "elastic_modulus": 210000, "poisson_ratio": D("0.3")}
G = D("9.80665")


# Arithmetic the decimal module lacks.


def series(x, start, first):
    """The sum of x^n / n! over every other n from `start`, its signs alternating."""
    term, total, n = first, first, start
    while abs(term) > D(10) ** -60:
        term *= -x * x / ((n + 1) * (n + 2))
        total += term
        n += 2
    return total


def cos(x):
    return series(D(x), 0, D(1))


def sin(x):
    return series(D(x), 1, D(x))


def cosh(x):
    return (D(x).exp() + (-D(x)).exp()) / 2


def sinh(x):
    return (D(x).exp() - (-D(x)).exp()) / 2


def root(of, low, high):
    """Where `of` is 0 between `low` and `high`, by halving, to 45 digits."""
    low, high = D(low), D(high)
    below = of(low) < 0
    assert below != (of(high) < 0), "no change of sign"
    while (high - low) > abs(high) * D(10) ** -45:
        middle = (low + high) / 2
        if (of(middle) < 0) == below:
            low = middle
        else:
            high = middle
    return (low + high) / 2


PI = root(lambda x: -sin(x), 3, 4)


# Vectors.


def dot(a, b):
    return sum(D(x) * D(y) for x, y in zip(a, b))


def cross(a, b):
    a, b = [D(x) for x in a], [D(x) for x in b]
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def add(*vectors):
    return [sum(map(D, parts)) for parts in zip(*vectors)]


def times(k, a):
    return [D(k) * D(x) for x in a]


def length(a):
    return dot(a, a).sqrt()


def unit(a):
    return times(1 / length(a), a)


# Statics.


def moment(at, force, about=(0, 0, 0)):
    """The moment in N m about a point of a force acting at another, both in mm."""
    return times(D("0.001"), cross(add(at, times(-1, about)), force))


def reaction(loads, about=None):
    """What holds a body against `loads`, each (where its resultant acts, the force): as much force
    and moment the other way."""
    force = times(-1, add(*(f for _, f in loads)))
    out = {"force": force, "moment": times(-1, add(*(moment(at, f) for at, f in loads)))}
    if about:
        out["moment_about"] = times(-1, add(*(moment(at, f, about) for at, f in loads)))
    return out


def flat(points):
    """A flat polygon's area, its unit normal by the right-hand rule, and its centroid."""
    first, total, sides = points[0], [D(0)] * 3, []
    for b, c in zip(points[1:], points[2:]):
        half = times(D("0.5"), cross(add(b, times(-1, first)), add(c, times(-1, first))))
        sides.append((half, times(D(1) / 3, add(first, b, c))))
        total = add(total, half)
    area, normal = length(total), unit(total)
    centre = times(1 / area, add(*(times(dot(half, normal), at) for half, at in sides)))
    return area, normal, centre


# Shapes. A shape's `solids` are fused in order; what follows says how each is made, and its faces are
# what a test finds the kernel's by: a flat one's outward normal, area, and centroid.


def sized(shape, volume, area):
    """`shape` with its volume and area, and the design's automatic size (1.5): the greater of the
    volume's cube root over 10 and the area's square root over 50, to the nanometre."""
    size = max(D(volume) ** (D(1) / 3) / 10, D(area).sqrt() / 50)
    shape.update(volume=D(volume), area=D(area), automatic_size=size.quantize(D("0.000001")))
    return shape


def face(normal, area, centre):
    return {"normal": normal, "area": D(area), "centre": centre}


def box(x, y, z, at=(0, 0, 0)):
    """The primitive `box`."""
    x, y, z = D(x), D(y), D(z)
    put = lambda *c: add(at, c)
    faces = {
        "x0": face([-1, 0, 0], y * z, put(0, y / 2, z / 2)),
        "x1": face([1, 0, 0], y * z, put(x, y / 2, z / 2)),
        "y0": face([0, -1, 0], x * z, put(x / 2, 0, z / 2)),
        "y1": face([0, 1, 0], x * z, put(x / 2, y, z / 2)),
        "z0": face([0, 0, -1], x * y, put(x / 2, y / 2, 0)),
        "z1": face([0, 0, 1], x * y, put(x / 2, y / 2, z)),
    }
    shape = {"made_by": "a box", "solids": [{"box": {"position": list(at), "size": [x, y, z]}}], "faces": faces}
    return sized(shape, x * y * z, 2 * (x * y + y * z + z * x))


def turned_bar():
    """The bar 100 x 10 x 10 turned 30 degrees about (1, 2, 2) / 3 through the origin, by the right hand:
    a turn's matrix is cos I + sin [u]x + (1 - cos) u u^T. A 10 x 10 square on a frame square to its
    length, padded 100."""
    axis, c, s = times(D(1) / 3, (1, 2, 2)), D(3).sqrt() / 2, D("0.5")
    turn = lambda v: add(times(c, v), times(s, cross(axis, v)), times((1 - c) * dot(axis, v), axis))
    along, up, side = turn((1, 0, 0)), turn((0, 1, 0)), turn((0, 0, 1))
    shape = box(100, 10, 10)
    shape["made_by"] = "a sketch's pad: a square on a frame square to the bar's length"
    outline = [[0, 0], [10, 0], [10, 10], [0, 10]]
    shape["solids"] = [{"pad": {"origin": [0, 0, 0], "x": up, "y": side, "outline": outline, "vector": times(100, along)}}]
    shape["faces"] = {name: {**f, "normal": turn(f["normal"]), "centre": turn(f["centre"])} for name, f in shape["faces"].items()}
    shape["axes"] = [along, up, side]
    return shape, turn


# The stepped block: two pads, the second on the first's top, so that no face of one lies in a face's plane
# of the other but where they meet, and none is split. Every face has an area of its own.
LOWER, UPPER, FLOOR, TOP = [(0, 0), (72, 0), (42, 40), (0, 40)], [(22, 6), (54, 6), (30, 24), (22, 24)], 18, 33
# A plane of three of its corners: 9x + 12y + 20z = 1218, whose unit normal is (0.36, 0.48, 0.8).
CORNERS = [(54, 6, 33), (42, 40, 18), (30, 24, 33)]
ABOUT = (10, -20, 30)


def stepped():
    faces = {}
    for part, names, low, high in ((LOWER, ("y0", "slant", "y1", "x0"), 0, FLOOR), (UPPER, ("y0", "slant", "y1", "x0"), FLOOR, TOP)):
        for name, a, b in zip(names, part, part[1:] + part[:1]):
            area, normal, centre = flat([(*a, low), (*b, low), (*b, high), (*a, high)])
            faces[("lower_" if low == 0 else "upper_") + name] = face(normal, area, centre)
    under = flat([(*p, 0) for p in reversed(LOWER)])
    inner = flat([(*p, FLOOR) for p in UPPER])
    outer = flat([(*p, FLOOR) for p in LOWER])
    top = flat([(*p, TOP) for p in UPPER])
    ledge = outer[0] - inner[0]
    faces["bottom"] = face(under[1], under[0], under[2])
    faces["ledge"] = face(outer[1], ledge, times(1 / ledge, add(times(outer[0], outer[2]), times(-inner[0], inner[2]))))
    faces["top"] = face(top[1], top[0], top[2])
    # A closed body: its faces' vectors come to nothing, an even pressure turns it about nothing, and a
    # third of the sum of each face's area times its distance from the origin is its volume.
    pushed = [times(f["area"], f["normal"]) for f in faces.values()]
    tiny = D(10) ** -40
    volume = outer[0] * FLOOR + inner[0] * (TOP - FLOOR)
    assert length(add(*pushed)) < tiny
    assert length(add(*(cross(f["centre"], p) for f, p in zip(faces.values(), pushed)))) < tiny
    assert abs(sum(dot(f["centre"], p) for f, p in zip(faces.values(), pushed)) / 3 - volume) < tiny
    assert len({f["area"] for f in faces.values()}) == len(faces) == 11
    centre = times(1 / volume, add(
        times(outer[0] * FLOOR, add(outer[2], (0, 0, -D(FLOOR) / 2))),
        times(inner[0] * (TOP - FLOOR), add(inner[2], (0, 0, D(TOP - FLOOR) / 2))),
    ))
    pad = lambda part, z, high: {"pad": {"origin": [0, 0, z], "x": [1, 0, 0], "y": [0, 1, 0], "outline": [list(p) for p in part], "vector": [0, 0, high]}}
    shape = {
        "made_by": "two sketches' pads, the second on the first's top",
        "solids": [pad(LOWER, 0, FLOOR), pad(UPPER, FLOOR, TOP - FLOOR)],
        "faces": faces, "centre_of_mass": centre,
        "plane": {"points": [list(p) for p in CORNERS], "normal": flat(CORNERS)[1]},
    }
    return sized(shape, volume, sum(f["area"] for f in faces.values()))


def pushes(shape):
    """Every load the stepped block is given, one at a time: its name, its text, and each resultant."""
    faces, plane = shape["faces"], shape["plane"]["normal"]
    named = faces["lower_slant"]["normal"]
    ways = [
        ("normal", "normal", None), ("x", "x", [1, 0, 0]), ("y", "y", [0, 1, 0]), ("z", "z", [0, 0, 1]),
        ("face", {"face": "lower_slant"}, named), ("plane", {"plane": "through_corners"}, plane),
        ("plane_reversed", {"plane": "through_corners", "plane_reversed": True}, times(-1, plane)),
    ]
    rows = []

    def push(name, on, load, forces):
        for back in (False, True):
            load_now = {**load, "faces": on, "reversed": back}
            rows.append((name + ("-reversed" if back else ""), load_now, [(at, times(-1, f) if back else f) for at, f in forces]))

    loaded = sorted(name for name in faces if name != "bottom")
    for name in loaded:
        f = faces[name]
        push(f"{name}-pressure", [name], {"type": "pressure", "pressure": 2}, [(f["centre"], times(-2 * f["area"], f["normal"]))])
        for way, along, direction in ways:
            into = times(-1, f["normal"]) if direction is None else direction
            push(f"{name}-force-{way}", [name], {"type": "force", "force": 1000, "share": "each", "along": along}, [(f["centre"], times(1000, into))])
    two = ["lower_y0", "upper_slant"]
    areas = sum(faces[name]["area"] for name in two)
    for share in ("each", "total"):
        for way, along, direction in (ways[0], ways[3]):
            forces = []
            for name in two:
                f = faces[name]
                part = D(1000) if share == "each" else 1000 * f["area"] / areas
                forces.append((f["centre"], times(part, direction or times(-1, f["normal"]))))
            push(f"two-faces-{share}-{way}", two, {"type": "force", "force": 1000, "share": share, "along": along}, forces)
    weight = D(STEEL["density"]) * D(10) ** -9 * shape["volume"] * G
    for way, along, direction in ways[1:]:
        load = {"type": "gravity", "acceleration": G, "along": along}
        for back in (False, True):
            name = f"gravity-{way}" + ("-reversed" if back else "")
            rows.append((name, {**load, "reversed": back}, [(shape["centre_of_mass"], times(-weight if back else weight, direction))]))
    return sorted(rows, key=lambda row: row[0])


def cylinder(radius, high):
    radius, high = D(radius), D(high)
    end, side = PI * radius**2, 2 * PI * radius * high
    faces = {
        "bottom": face([0, 0, -1], end, [0, 0, 0]),
        "side": {"normal": None, "radius": radius, "area": side, "centre": [0, 0, high / 2]},
        "top": face([0, 0, 1], end, [0, 0, high]),
    }
    shape = {"made_by": "a cylinder", "solids": [{"cylinder": {"position": [0, 0, 0], "radius": radius, "height": high}}], "faces": faces}
    return sized(shape, end * high, 2 * end + side)


def quarter(inner, outer, high):
    """A quarter of a pipe about z, from x to y."""
    a, b, high = D(inner), D(outer), D(high)
    end = PI * (b * b - a * a) / 4
    out = 4 * (b**3 - a**3) / (3 * PI * (b * b - a * a))
    faces = {
        "bore": {"normal": None, "radius": a, "area": PI * a * high / 2},
        "outside": {"normal": None, "radius": b, "area": PI * b * high / 2},
        "x0": face([-1, 0, 0], (b - a) * high, [0, (a + b) / 2, high / 2]),
        "y0": face([0, -1, 0], (b - a) * high, [(a + b) / 2, 0, high / 2]),
        "z0": face([0, 0, -1], end, [out, out, 0]),
        "z1": face([0, 0, 1], end, [out, out, high]),
    }
    outline = [[a, 0], [b, 0], {"arc_about": [0, 0], "to": [0, b]}, [0, a], {"arc_about": [0, 0], "clockwise": True, "to": [a, 0]}]
    shape = {
        "made_by": "a sketch's pad: two lines and two arcs",
        "solids": [{"pad": {"origin": [0, 0, 0], "x": [1, 0, 0], "y": [0, 1, 0], "outline": outline, "vector": [0, 0, high]}}],
        "faces": faces,
    }
    return sized(shape, end * high, 2 * end + 2 * (b - a) * high + PI * (a + b) * high / 2)


def sleeved_bar():
    """A bar 20 x 20, 250 long, that a face holds on every side, and 50 more of it, 16 x 16, free. The free
    part is set in from the held one's sides so that what's held is whole faces."""
    held, free = box(250, 20, 20), box(50, 16, 16, (250, 2, 2))
    faces = {name: held["faces"][name] for name in ("x0", "y0", "y1", "z0", "z1")}
    faces["step"] = face([1, 0, 0], 400 - 256, [250, 10, 10])
    faces["end"] = free["faces"]["x1"]
    faces.update({f"free_{name}": free["faces"][name] for name in ("y0", "y1", "z0", "z1")})
    shape = {"made_by": "two boxes fused", "solids": held["solids"] + free["solids"], "faces": faces}
    return sized(shape, held["volume"] + free["volume"], sum(f["area"] for f in faces.values()))


HOLES, HOLE = [(40, 12), (40, 28)], D("2.75")


def bracket(radius):
    """M4.9's bracket (crates/silico-cli/tests/bracket/spec.md), its inside corner sharp or filleted: its
    volume, its flat top's area, and that top's centroid, the two holes' rims left out of both."""
    start, hole, across = 5 + D(radius), PI * HOLE**2, D(40)
    whole = (60 - start) * across
    area = whole - 2 * hole
    centre = [(whole * (start + 60) / 2 - 2 * hole * 40) / area, D(20), D(5)]
    # The corner's square less its quarter circle, and that shape's centroid from the corner.
    filled = (1 - PI / 4) * D(radius) ** 2
    parts = [(60 * across * 5, (30, 20, D("2.5"))), (5 * across * 45, (D("2.5"), 20, D("27.5")))]
    parts += [(-hole * 5, (x, y, D("2.5"))) for x, y in HOLES] + [(-hole * 5, (D("2.5"), y, 35)) for _, y in HOLES]
    skin = 2 * (60 * 5 + 45 * 5) + across * (60 + 50 + 5 + 5) + (60 - start) * across + (50 - start) * across
    skin += 4 * (2 * PI * HOLE * 5 - 2 * hole)
    if radius:
        r = D(radius)
        # About the arc's centre (10, 10): the square's first moment less the quarter's, r^3 / 3.
        off = 5 + r - (r**3 / 2 - r**3 / 3) / filled
        parts.append((filled * across, (off, 20, off)))
        skin += 2 * filled + PI / 2 * r * across
    volume = sum(v for v, _ in parts)
    mass = times(1 / volume, add(*(times(v, at) for v, at in parts)))
    faces = {"back": face([-1, 0, 0], 50 * across - 2 * hole, None), "flat_top": face([0, 0, 1], area, centre)}
    shape = {
        "made_by": "crates/silico-cli/tests/bracket/spec.md's sketch, pad, and pockets" + (", and its fillet" if radius else ""),
        "solids": None, "faces": faces, "centre_of_mass": mass,
    }
    return sized(shape, volume, skin)


SHAPES = {
    "bar": box(100, 10, 10),
    "bar_1000": box(1000, 10, 10),
    "bar_sleeved": sleeved_bar(),
    "bar_turned": turned_bar()[0],
    "block": box(60, 40, 30),
    "bracket_filleted": bracket(5),
    "bracket_sharp": bracket(0),
    "cylinder": cylinder(10, 30),
    "pipe_quarter": quarter(30, 50, 20),
    "plate_fine": box(200, 200, 4),
    "stepped_block": stepped(),
    "strip_1": box(300, 20, 1),
    "strip_1_far": box(300, 20, 1, (1000, 1000, 1000)),
    "strip_free": box(1000, 10, 1),
    "strip_rubber": box(400, 20, 1),
    "strip_thinnest": box(300, 12, D("0.3")),
    "strip_too_thin": box(500, 10, D("0.2")),
}


# Beams.


def bending(material, long, wide, deep, force):
    """A cantilever's tip: PL^3/3EI, PL/kGA with k = 5/6, and the turn of its end, PL^2/2EI."""
    young, second = D(material["elastic_modulus"]), D(wide) * D(deep) ** 3 / 12
    shear = young / (2 * (1 + D(material["poisson_ratio"])))
    down = D(force) * D(long) ** 3 / (3 * young * second), D(force) * D(long) / (D(5) / 6 * shear * D(wide) * D(deep))
    return *down, D(force) * D(long) ** 2 / (2 * young * second)


def waves(material, root_of, long, deep):
    """Euler and Bernoulli's beam: z^2 / (2 pi L^2) sqrt(E / rho) h / sqrt(12), z a root of its equation. The
    length in mm and rho in kg/m^3 give Hz with sqrt(E / rho) in mm/s."""
    return root_of**2 / (2 * PI * D(long) ** 2) * speed(material) * D(deep) / D(12).sqrt()


def speed(material):
    """sqrt(E / rho), in mm/s: an MPa is 10^6 Pa, and a metre 1,000 mm."""
    return (D(material["elastic_modulus"]) * 10**6 / D(material["density"])).sqrt() * 1000


def clamped(n):
    """The n-th root of cos z cosh z = -1."""
    return root(lambda z: cos(z) * cosh(z) + 1, *(("1.8", "1.9") if n == 1 else (PI * (n - 1), PI * n)))


def unheld(n):
    """The n-th root of cos z cosh z = 1 above 0."""
    return root(lambda z: cos(z) * cosh(z) - 1, PI * n, PI * (n + 1))


def timoshenko(material, long, side, held, guess, sideways=1):
    """A square Timoshenko beam's frequency near `guess`, k = 5/6. Its two equations,
        kGA (w'' - psi') = -rho A W w,  EI psi'' + kGA (w' - psi) = -rho I W psi,  W = (2 pi f)^2,
    have w = cosh(px) with psi = g sinh(px), g = (kGA p^2 + rho A W) / (kGA p), and w = cos(qx) with
    psi = -h sin(qx), h = (kGA q^2 - rho A W) / (kGA q), and the odd pair alike. A free end has no moment,
    psi' = 0, and no shear, w' = psi; a held one w = psi = 0. `sideways` is 1 for a free beam's even
    shapes about its middle and -1 for its odd ones."""
    young, area, second = D(material["elastic_modulus"]), D(side) ** 2, D(side) ** 4 / 12
    shear = D(5) / 6 * young / (2 * (1 + D(material["poisson_ratio"]))) * area
    heavy = D(material["density"]) * D(10) ** -12
    stiff = young * second

    def ends(hertz):
        w2 = (2 * PI * hertz) ** 2
        b = heavy * w2 * (shear * second + area * stiff)
        c = heavy * area * w2 * (heavy * second * w2 - shear)
        spread = (b * b - 4 * shear * stiff * c).sqrt()
        p, q = ((spread - b) / (2 * shear * stiff)).sqrt(), ((spread + b) / (2 * shear * stiff)).sqrt()
        g, h = (shear * p * p + heavy * area * w2) / (shear * p), (shear * q * q - heavy * area * w2) / (shear * q)
        if held:
            x = D(long)
            k = g / h
            one = (g * p * cosh(p * x) + h * q * cos(q * x), (p - g) * sinh(p * x) + (q - h) * sin(q * x))
            two = (g * p * sinh(p * x) + k * h * q * sin(q * x), (p - g) * cosh(p * x) - k * (q - h) * cos(q * x))
        else:
            x = D(long) / 2
            if sideways == 1:
                one, two = (g * p * cosh(p * x), (p - g) * sinh(p * x)), (-h * q * cos(q * x), (h - q) * sin(q * x))
            else:
                one, two = (g * p * sinh(p * x), (p - g) * cosh(p * x)), (-h * q * sin(q * x), (q - h) * cos(q * x))
        return one[0] * two[1] - one[1] * two[0]

    return root(ends, D(guess) * D("0.97"), D(guess) * D("1.03"))


# The cases.

EXACT, SMOOTH, THEORY, PUBLISHED, SINGULAR = "exact", "smooth", "theory", "published", "singular"


def says(what, value, unit_, formula, source, at=None, **more):
    """One expected value. `floor` is the reference's own relative error, 0 where the formula is the
    solid's exact answer; each says otherwise where it isn't."""
    row = {"what": what, "at": at, "value": value, "unit": unit_, "formula": formula, "source": source}
    row["floor"] = more.pop("floor", D(0))
    return {**row, "bound": None, **more}


def rests(on, held, about=None):
    """A reaction, over one fixture or all."""
    return says("reaction", {k: v for k, v in held.items()}, "N, N m", "the loads' force and moment, turned round", "statics", on, **({"about": about} if about else {}))


def fixed(*faces):
    return {"type": "fixed", "faces": list(faces)}


def roller(*faces):
    return {"type": "roller", "faces": list(faces)}


def force(newtons, faces, along, back=False, share="each"):
    return {"type": "force", "force": newtons, "share": share, "faces": list(faces), "along": along, "reversed": back}


CORNER = [roller("x0"), roller("y0"), roller("z0")]
HOOKE = "Hooke's law: a uniform stress satisfies every equation and every face"


def pulled(poisson, load, turned=False):
    """A bar in even tension: sigma = F / A, u = sigma L / E, and each side in by nu sigma h / E."""
    material = {"density": None, "elastic_modulus": 210000, "poisson_ratio": D(poisson)}
    stress = D(10000) / 100
    along, side = stress * 100 / 210000, -D(poisson) * stress * 10 / 210000
    turn = turned_bar()[1] if turned else (lambda v: [D(x) for x in v])
    a = turn((1, 0, 0))
    tensor = [stress * a[i] * a[j] for i, j in ((0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (2, 0))]
    far = turn((along, side, side))
    out = [
        says("von Mises stress", stress, "MPa", "F / A", HOOKE, "every node"),
        says("stress, xx yy zz xy yz zx", tensor, "MPa", "F / A along the bar alone, sigma a a^T", HOOKE, "every node"),
        says("movement along the bar", along, "mm", "sigma L / E", HOOKE, "x1"),
        says("movement square to y1, outward", side, "mm", "-nu sigma h / E", HOOKE, "y1"),
        says("movement square to z1, outward", side, "mm", "-nu sigma h / E", HOOKE, "z1"),
        says("movement", far, "mm", "the three, together", HOOKE, turn((100, 10, 10))),
        says("greatest movement", length(far), "mm", "the root of the sum of the three's squares", HOOKE, turn((100, 10, 10))),
        rests("x0", reaction([(turn((100, 5, 5)), times(10000, a))])),
        rests("y0", reaction([((0, 0, 0), (0, 0, 0))])),
        rests("z0", reaction([((0, 0, 0), (0, 0, 0))])),
    ]
    loads = [force(10000, ["x1"], "normal", True)] if load == "force" else [{"type": "pressure", "pressure": 100, "faces": ["x1"], "reversed": True}]
    return material, loads, out


def cases():
    made = []

    def case(name, row, step, kind, shape, material, fixtures, loads, expected, note="", **more):
        made.append({"name": name, "row": row, "step": step, "kind": kind, "shape": shape, "material": material, "fixtures": fixtures, "loads": loads, "expected": expected, "note": note, **more})

    # The bar.
    for name, poisson, load in (("bar_force", "0.3", "force"), ("bar_pressure", "0.3", "pressure"), ("bar_poisson_0_49", "0.49", "force"), ("bar_poisson_below_0", "-0.3", "force")):
        material, loads, out = pulled(poisson, load)
        note = "Even tension. The greatest movement is the length of all three parts at the far corner, not the 0.0476190 along the bar."
        if name == "bar_force":
            for strength in (250, 200):
                out.append(says("least safety factor", D(strength) / 100, "", "yield / von Mises stress", "docs/design/simulation.md, 8", "every node", yield_strength=strength, step="SIM.9"))
        case(name, "16.1, the bar" + ("" if poisson == "0.3" else " at other Poisson's ratios"), "SIM.6", EXACT, "bar", material, CORNER, loads, out, note)
    material, loads, out = pulled("0.3", "force", turned=True)
    note = "The bar turned 30 degrees about (1, 2, 2) / 3 through the origin, by the right hand, so every normal has three parts. Its two side rollers push on nothing."
    case("bar_turned", "16.1, the first, turned", "SIM.6", EXACT, "bar_turned", material, CORNER, loads, out, note)

    # Its own weight along it: rho g = 8,000e-9 kg/mm^3 x 125,000 m/s^2 = 1 N/mm^3.
    material = {"density": 8000, "elastic_modulus": 210000, "poisson_ratio": D(0)}
    pull = D(8000) * D(10) ** -9 * 125000
    moved = lambda x: pull * (100 * D(x) - D(x) ** 2 / 2) / 210000
    out = [says("von Mises stress", pull * (100 - x), "MPa", "rho g (L - x)", "statics of what hangs past x; exact with nu = 0", [x, 5, 5]) for x in (0, 25, 50)]
    out += [says("movement along the bar", moved(x), "mm", "rho g (L x - x^2 / 2) / E", "the stress over E, summed from the held end", [x, 5, 5]) for x in (50, 100)]
    out += [says("greatest movement", moved(100), "mm", "rho g L^2 / 2E", "the same", "x1"), rests("x0", reaction([((50, 5, 5), (pull * 10000, 0, 0))]))]
    loads = [{"type": "gravity", "acceleration": 125000, "along": "x", "reversed": False}]
    case("bar_hung", "16.1, at nu 0 and 8,000 kg/m3", "SIM.6", EXACT, "bar", material, CORNER, loads, out, "The movement is a quadratic, which a straight-sided C3D10 holds exactly, and the stress a line.")

    weight = D(7850) * D(10) ** -9 * 10000 * G
    out = [says("weight", weight, "N", "rho V g", "statics"), rests("x0", reaction([((50, 5, 5), (0, 0, -weight))]))]
    loads = [{"type": "gravity", "acceleration": G, "along": "z", "reversed": True}]
    case("bar_weight", "16.1, the bar under gravity", "SIM.6", EXACT, "bar", STEEL, [fixed("x0")], loads, out, "The row gives neither how it's held nor which way gravity acts: here one end is fixed and gravity is along -z, so its moment tells too. Only the reaction is exact.")

    # The stepped block.
    shape = SHAPES["stepped_block"]
    rows = [{"name": name, "load": load, "step": "SIM.8" if isinstance(load.get("along"), dict) else "SIM.6", **reaction(forces, ABOUT)} for name, load, forces in pushes(shape)]
    note = "Fixed on its bottom, one load at a time. Each load's resultant acts at its face's centroid, or the body's; the moments are about the origin, and `moment_about` about `about`. All four lower sides share an edge with the held face, so part of a load on one goes straight into the fixture. Any mesh: a flat, straight-edged face's nodal forces keep its load's force and moment, and the solve keeps both."
    case("stepped_block", "16.1, a stepped block", "SIM.6", EXACT, "stepped_block", STEEL, [fixed("bottom")], None, [], note, about=ABOUT, rows=rows, formula="reaction = -(F, c x F)", source="statics", floor=D(0), bound=None)

    # `total` over a curved face and a flat one.
    shape = SHAPES["cylinder"]
    side, top = (shape["faces"][name]["area"] for name in ("side", "top"))
    share = [700 * side / (side + top), 700 * top / (side + top)]
    out = [
        says("share", share[0], "N", "F x 2 pi r h / (2 pi r h + pi r^2) = F x 2h / (2h + r)", "the areas by hand", "side"),
        says("share", share[1], "N", "F x r / (2h + r)", "the areas by hand", "top"),
        says("reaction's force", [-700, 0, 0], "N", "the load, turned round", "statics", "bottom"),
        says("reaction's moment", reaction([((0, 0, 15), (share[0], 0, 0)), ((0, 0, 30), (share[1], 0, 0))])["moment"], "N m", "-(600 x 15 + 100 x 30) about y", "statics", "bottom", kind=SMOOTH),
    ]
    note = "The shares and the reaction's force are exact on any mesh. The moment isn't: where a curved face's weights act is the mesh's (the design's 2.1). Shared half and half it would be -15.75 N m."
    case("cylinder_total", "16.1, `total` over a cylinder's side and a flat face", "SIM.6", EXACT, "cylinder", STEEL, [fixed("bottom")], [force(700, ["side", "top"], "x", share="total")], out, note)

    # The cantilever.
    material = {"density": None, "elastic_modulus": 210000, "poisson_ratio": D(0)}
    bent, sheared, slope = bending(material, 100, 10, 10, 1000)
    tip, second = bent + sheared, D(10) ** 4 / 12
    at = lambda x: 1000 * (100 - D(x)) * 5 / second
    beam = "Timoshenko's beam, k = 5/6"
    down = [force(1000, ["x1"], "z", True)]
    out = [
        says("movement along z", -tip, "mm", "-(P L^3 / 3EI + P L / kGA)", beam, [100, 5, 5], floor=D("0.00005")),
        says("greatest movement", (tip**2 + (slope * 5) ** 2).sqrt(), "mm", "the root of the tip's square and of (P L^2 / 2EI) h / 2 squared, along x", beam, "x1's edges at z0 and at z1, both", floor=D("0.00011")),
        rests("x0", reaction([((100, 5, 5), (0, 0, -1000))])),
    ]
    out[-1]["kind"] = EXACT
    note = "The row gives no modulus: 210,000 MPa, as the bar's. The solid, by spectral elements that aren't in this folder, moves 1.916111 at the end face's middle (0.004% under), 1.916372 along its two edges (0.009% over), and 1.921705 in all there."
    case("cantilever_tip", "16.1, a cantilever", "SIM.6", THEORY, "bar", material, [fixed("x0")], down, out, note)
    out = [says("stress along x", at(x), "MPa", "P (L - x) c / I", "beam theory; exact away from both ends", [x, 5, 10], floor=D("0.00001")) for x in (10, 50)]
    out += [says("von Mises stress", at(10), "MPa", "the same: nothing else acts on the top", "beam theory", [10, 5, 10], floor=D("0.00001"))]
    note = "With nu = 0 the wall stops nothing from thinning, and what it does to the shear dies out as e^(-3.7488 x / c), 0.00055 of itself one depth away. Spectral elements that aren't in this folder have 539.9955 there, 0.0008% under."
    case("cantilever_one_depth", "16.1, one depth from the root", "SIM.6", SMOOTH, "bar", material, [fixed("x0")], down, out, note)
    # Williams's corner of 90 degrees, one side held and one free, in plane strain, k = 3 - 4 nu:
    # k sin^2(l pi / 2) = (k + 1)^2 / 4 - l^2, the stress as r^(l - 1).
    k = 3 - 4 * STEEL["poisson_ratio"]
    grows = root(lambda x: k * sin(x * PI / 2) ** 2 - (k + 1) ** 2 / 4 + x * x, "0.5", "0.9")
    out = [says("highest von Mises stress, a mesh's over one twice as coarse", None, "", "2^(1 - l) once the mesh is fine, along an edge", "Williams's corner, k sin^2(l pi/2) = (k + 1)^2/4 - l^2, k = 3 - 4 nu", "x0's edges", floor=None, at_least=D("1.1"), tends_to=D(2) ** (1 - grows))]
    note = "No value: it passes any bound as the mesh is refined. The design asks for a rise of 10% from the default size to half of it. Along an edge the rise tends to 22% from below, and the solver study's own at the edge's middle was 7% from 5 mm to 2.5 and 14% from 2.5 to 1.25, so 10% holds at the default 2.15 and not at a coarser size."
    case("cantilever_held_edge", "16.1, at nu 0.3, its held edge", "SIM.10", SINGULAR, "bar", {**material, "poisson_ratio": D("0.3")}, [fixed("x0")], down, out, note, warning="stress_at_fixture")

    # The pipe. sigma_r and sigma_theta add to the same everywhere, so it thins evenly and nothing acts along z.
    a, b, p, young, poisson = D(30), D(50), D(1), D(210000), D("0.3")
    k = p * a * a / (b * b - a * a)
    hoop, radial = (lambda r: k * (1 + b * b / (r * r))), (lambda r: k * (1 - b * b / (r * r)))
    mises = lambda r: (((hoop(r) - radial(r)) ** 2 + radial(r) ** 2 + hoop(r) ** 2) / 2).sqrt()
    out_by = lambda r: r / young * (hoop(r) - poisson * radial(r))
    shorter = poisson * 2 * k / young * 20
    lame = "Lame's thick cylinder, its ends free: exact for the solid, since sigma_r + sigma_theta is even"
    six = D("0.000005")
    out = [
        says("hoop stress", hoop(a), "MPa", "p (b^2 + a^2) / (b^2 - a^2)", lame, "r = 30", floor=six),
        says("radial stress", radial(a), "MPa", "-p", lame, "r = 30", floor=six),
        says("von Mises stress", mises(a), "MPa", "sqrt(((s_t - s_r)^2 + s_r^2 + s_t^2) / 2)", lame, "r = 30", floor=six),
        says("hoop stress", hoop(b), "MPa", "2 p a^2 / (b^2 - a^2)", lame, "r = 50", floor=six),
        says("movement outward", out_by(a), "mm", "(a / E) (s_t - nu s_r)", lame, "r = 30", floor=six),
        says("movement outward", out_by(b), "mm", "(b / E) s_t", lame, "r = 50", floor=six),
        says("movement along z", -shorter, "mm", "-nu (s_r + s_t) L / E", lame, "z1", floor=six),
        says("greatest movement", (out_by(a) ** 2 + shorter**2).sqrt(), "mm", "the root of the outward's and z's squares", lame, "r = 30 on z1", floor=six),
        says("reaction's force", [-p * a * 20, 0, 0], "N", "-p a L, the pressure on the bore as seen along x", "statics; exact on any mesh, as the bore's four edges lie in the planes they should", "x0", kind=EXACT),
        says("reaction's force", [0, -p * a * 20, 0], "N", "-p a L", "statics", "y0", kind=EXACT),
        says("reaction's force", [0, 0, 0], "N", "nothing acts along z", "statics", "z0", kind=EXACT),
        says("reaction's moment, all three", [p * a * 200 / 1000, -p * a * 200 / 1000, 0], "N m", "(p a L^2 / 2, -p a L^2 / 2, 0): the push passes through the axis at half the height", "statics", "all"),
    ]
    note = "A quarter, on rollers on its two cuts and one end. Its highest stress is on the bore. With a roller on both ends it would be another answer (plane strain)."
    case("pipe", "16.1, a thick cylinder", "SIM.6", SMOOTH, "pipe_quarter", {**material, "poisson_ratio": poisson}, CORNER, [{"type": "pressure", "pressure": 1, "faces": ["bore"], "reversed": False}], out, note)

    # Movements set by hand.
    young, poisson = D(200000), D("0.25")
    shear, volume = young / (2 * (1 + poisson)), young * poisson / ((1 + poisson) * (1 - 2 * poisson))
    grad = [[D("1e-4"), D("1.25e-4"), D(0)], [D(0), D("2e-4"), D("2.5e-4")], [D("5e-4"), D(0), D("3e-4")]]
    trace = grad[0][0] + grad[1][1] + grad[2][2]
    s = [volume * trace + 2 * shear * grad[i][i] for i in range(3)] + [shear * (grad[i][j] + grad[j][i]) for i, j in ((0, 1), (1, 2), (2, 0))]
    mises = (((s[0] - s[1]) ** 2 + (s[1] - s[2]) ** 2 + (s[2] - s[0]) ** 2) / 2 + 3 * (s[3] ** 2 + s[4] ** 2 + s[5] ** 2)).sqrt()
    out = [
        says("stress, xx yy zz xy yz zx", s, "MPa", "lambda tr(e) I + 2 mu e, lambda = mu = 80,000", "Hooke's law", "every node"),
        says("von Mises stress", mises, "MPa", "sqrt(((sx - sy)^2 + (sy - sz)^2 + (sz - sx)^2) / 2 + 3 (txy^2 + tyz^2 + tzx^2))", "von Mises", "every node"),
    ]
    note = "Every node of any mesh of any shape moved by u = g x, its gradient's rows below: six stresses all unlike, and a gradient that isn't its own transpose, so a shear in another's place shows. No solver."
    case("three_shears", "16.1, a stress with three distinct shears", "SIM.3", EXACT, None, {"density": None, "elastic_modulus": young, "poisson_ratio": poisson}, None, None, out, note, gradient=grad)

    poisson, by_z, by_y = D("0.3"), D("1e-5"), D("1.5e-5")
    nodes = [[0, 0, 0], [10, 0, 1], [1, 10, 0], [0, 2, 10], [9, 8, 9]]
    for one in ((0, 1, 2, 3), (1, 2, 3, 4)):
        edges = [add(nodes[n], times(-1, nodes[one[0]])) for n in one[1:]]
        assert dot(cross(edges[0], edges[1]), edges[2]) > 0, "an element inside out"
    out = [says("stress along x, the only one", young * (by_z * z + by_y * y), "MPa", "E (k_z z + k_y y)", "bending with no shear, Saint-Venant's: exact in three dimensions", [x, y, z]) for x, y, z in nodes]
    note = "Two straight C3D10s, (1, 2, 3, 4) and (2, 3, 4, 5) of the five corners below, midnodes halfway, each node moved by u_x = x (k_z z + k_y y); u_y = -k_y (x^2 + nu (y^2 - z^2)) / 2 - nu k_z y z; u_z = -k_z (x^2 + nu (z^2 - y^2)) / 2 - nu k_y y z; k_z = 1e-5 and k_y = 1.5e-5 a mm. Each corner has its own stress, the same from both elements; a midnode has the mean of its two. No solver."
    case("two_elements_bent", "16.1, bending on two elements", "SIM.3", EXACT, None, {"density": None, "elastic_modulus": young, "poisson_ratio": poisson}, None, None, out, note, corners=nodes)

    # NAFEMS.
    out = [says("stress along y", D("-5.38"), "MPa", "none: a published figure", "NAFEMS LE10 (The Standard NAFEMS Benchmarks, TNSB, Rev. 3, October 1990), as the Abaqus Benchmarks Manual 6.9, 4.2.10, cites it", [2000, 0, 300], floor=None)]
    note = "In mm: between the ellipses (x/2000)^2 + (y/1000)^2 = 1 and (x/3250)^2 + (y/2750)^2 = 1, x and y at least 0, from z = -300 to 300. Held: y on y = 0; x on x = 0; x and y on the outer face; z along that face's line at z = 0. 1 MPa down on the top. Spectral elements that aren't in this folder come to between -5.34 and -5.36, and the solver study's finest meshes to -5.34 and -5.40, so the figure itself may be some 0.6% over. The solid needs no ellipse drawn: a circle of 3,250 on a frame tipped about x, padded along z, is the outer wall (its tip's cosine 2750/3250), one of 2,000 tipped 60 degrees the inner, each cut square by a box, and two halves fused at z = 0 leave the line it's held along an edge."
    case("nafems_le10", "16.1, NAFEMS LE10", "SIM.6", PUBLISHED, None, {"density": None, "elastic_modulus": 210000, "poisson_ratio": poisson}, None, None, out, note)

    # Thin parts, and what holds one.
    thin = [
        ("thin_block", "block", 1000, [fixed("x0")], "x1", "sound: the stout one the others are set against"),
        ("thin_strip_1", "strip_1", D("0.1"), [fixed("x0")], "x1", "sound: 300 times as long as deep"),
        ("thin_strip_1_far", "strip_1_far", D("0.1"), [fixed("x0")], "x1", "sound: the same, its corner at (1000, 1000, 1000)"),
        ("thin_strip_thinnest", "strip_thinnest", D("0.01"), [fixed("x0")], "x1", "sound: 1,000 times as long as deep. Rounding may be worth some 0.0004 of the load here, so its reactions are good to three or four digits, not six"),
        ("thin_bar_sleeved", "bar_sleeved", 100, [fixed("x0", "y0", "y1", "z0", "z1")], "end", "sound: held on every side for 250 of its 300"),
        ("thin_plate_200000_nodes", "plate_fine", 100, [fixed("x0")], "x1", "sound, at a size that gives at least 200,000 nodes: about 2 mm. A plate and not a block, since a block of so many needs more memory than half a hosted runner's 16 GB"),
        ("thin_strip_refused", "strip_too_thin", D("0.001"), [fixed("x0")], "x1", "refused, as too thin for its length, 2,500 times: rounding is worth more than a thousandth of its load. These are the reactions it would have had"),
    ]
    for name, shape, newtons, fixtures, on, ends in thin:
        centre = SHAPES[shape]["faces"][on]["centre"]
        held = rests("all", reaction([(centre, (0, 0, -D(newtons)))]))
        case(name, "16.1, what rounding does to a thin part", "SIM.6", EXACT, shape, {**material, "poisson_ratio": D("0.3")}, fixtures, [force(newtons, [on], "z", True)], [held], "The row gives no load: here one end is fixed and the other pushed down. " + ends[0].upper() + ends[1:] + ".", ends="refused" if ends.startswith("refused") else "sound")

    # The bracket.
    for name, radius in (("bracket_sharp", 0), ("bracket_filleted", 5)):
        shape = SHAPES[name]
        centre = shape["faces"]["flat_top"]["centre"]
        out = [rests("back", reaction([(centre, (0, 0, -500))]))]
        if radius:
            hole = PI * HOLE**2
            turn_ = D(500) / shape["faces"]["flat_top"]["area"] * (40 * 40 * 20 - 2 * hole * 20)
            out.append(says("von Mises stress", 6 * turn_ / (40 * 5**2), "MPa", "6M / b t^2, M = (500 / A) (40 x 40 x 20 - 2 x 23.758 x 20) N mm, what lies past x = 20", "a beam's bending", [20, 0, 5], floor=D("0.007"), kind=THEORY))
        note = "500 N down on the base's flat top, spread evenly over it, the holes' area left out. The top starts where the corner ends."
        if radius:
            note += " Spectral elements that aren't in this folder give 48.0 there (the stress along x is 47.9, and the load's own 0.256 MPa into the face adds half itself), and 43.3 halfway across, at y = 20, for nu = 0.3."
        case(name, "16.4, the bracket", "SIM.12", EXACT, name, {"density": 2700, "elastic_modulus": 70000, "poisson_ratio": D("0.3")}, [fixed("back")], [force(500, ["flat_top"], "z", True)], out, note)

    # Frequencies.
    steel = {**STEEL, "density": 7900, "poisson_ratio": D(0)}
    c = speed(steel) / 1000
    wave = "a bar's waves along it, one-dimensional and exact with nu = 0"
    sides = [roller("y0"), roller("z0")]
    out = [says("frequency", n * c / 4, "Hz", f"{n} sqrt(E / rho) / 4L", wave, None, mode=i, floor=six) for i, n in enumerate((1, 3, 5), 1)]
    note = "On rollers on two sides that meet, its bending, its twist, and its two sides' breathing in and out below some 80 kHz are gone. The odd multiples of the first."
    case("frequency_bar_held", "16.1, the bar's frequencies", "SIM.14", EXACT, "bar_1000", steel, CORNER, None, out, note, modes=3, rigid=[])
    out = [says("frequency", n * c / 2, "Hz", f"{n} sqrt(E / rho) / 2L", wave, None, mode=n, floor=six) for n in (1, 2, 3)]
    case("frequency_bar_sliding", "16.1, the same, on the two sides alone", "SIM.14", EXACT, "bar_1000", steel, sides, None, out, "The whole multiples of the first.", modes=3, rigid=[{"motion": "slide", "axis": "x"}])
    middle = [30, 20, 15]
    free = [{"motion": "slide", "axis": axis} for axis in "xyz"] + [{"motion": "turn", "axis": axis, "point": middle} for axis in "xyz"]
    case("frequency_block_free", "16.1, a block nothing holds", "SIM.14", EXACT, "block", STEEL, [], None, [says("free motions", 6, "", "three slides, and three turns about its centre of mass", "statics")], "Slides before turns. `modes` counts from the first above them.", modes=8, rigid=free)
    ends = lambda long: [{"motion": "slide", "axis": axis} for axis in "xyz"] + [{"motion": "turn", "axis": axis, "point": long} for axis in "xyz"]
    out = []
    for n, (guess, even, floor) in enumerate(((5135, 1, "0.0007"), (13357, -1, "0.0022"))):
        hertz = timoshenko(STEEL, 100, 10, False, guess, even)
        out += [says("frequency", hertz, "Hz", "the free beam's equation, below", beam + ", with its section's turning", None, mode=2 * n + i, floor=D(floor)) for i in (1, 2)]
    case("frequency_bar_free", "16.1, a bar nothing holds", "SIM.14", THEORY, "bar", STEEL, [], None, out, "Each twice, its section being square; its first twist is near 14,700 Hz. The solid's, by spectral elements that aren't in this folder, are 5,138.2 and 13,385.", modes=4, rigid=ends([50, 5, 5]))
    out = [says("frequency", waves(STEEL, unheld(1), 1000, 1), "Hz", "z^2 / (2 pi L^2) sqrt(E / rho) h / sqrt(12), cos z cosh z = 1, z = 4.7300407", "Euler and Bernoulli's beam", None, mode=1, floor=D("0.0001"))]
    case("frequency_strip_free", "16.1, a free strip", "SIM.14", THEORY, "strip_free", STEEL, [], None, out, "Shear and turning take 4 parts in a million off it.", modes=1, rigid=ends([500, 5, D("0.5")]))
    rubber = {"density": 1100, "elastic_modulus": 1, "poisson_ratio": D(0)}
    out = [says("frequency", waves(rubber, clamped(n), 400, 1), "Hz", f"z^2 / (2 pi L^2) sqrt(E / rho) h / sqrt(12), cos z cosh z = -1, z = {z}", "Euler and Bernoulli's beam", None, mode=n, floor=D("0.0001")) for n, z in ((1, "1.8751041"), (2, "4.6940911"))]
    out[1]["never_first"] = True
    case("frequency_strip_rubber", "16.1, a rubber strip", "SIM.14", THEORY, "strip_rubber", rubber, [fixed("x0")], None, out, "Asked for one mode, the first is the answer. `ccx` looks nearest an eigenvalue of 1, 0.1592 Hz, and the second is nearer.", modes=1, rigid=[])
    hertz = timoshenko(STEEL, 100, 10, True, 829)
    out = [says("frequency", hertz, "Hz", "the held beam's equation, below", beam + ", with its section's turning", None, mode=n, floor=D("0.0045")) for n in (1, 2)]
    case("frequency_cantilever", "16.1, a cantilever's", "SIM.14", THEORY, "bar", STEEL, [fixed("x0")], None, out, "A pair, each in the other's `near`. The wall also stops the section from thinning, which the beam leaves out: the solid's, by spectral elements that aren't in this folder, is 832.7, 0.45% over.", modes=2, rigid=[], near=[[1, 2]])
    return sorted(made, key=lambda c: c["name"])


# Writing. Every number is a decimal in full, or, where that doesn't end, to 15 digits.


def number(value):
    if isinstance(value, int):
        return str(value)
    value = +value
    if abs(value) < D(10) ** -35:
        return "0"
    short = value.quantize(D(1).scaleb(value.adjusted() - 14)) if value.normalize().as_tuple().exponent < value.adjusted() - 14 else value
    text = f"{short:f}"
    return text.rstrip("0").rstrip(".") if "." in text else text


def written(value):
    if value is None or isinstance(value, (bool, str)):
        return json.dumps(value, ensure_ascii=False)
    if isinstance(value, dict):
        return "{" + ", ".join(f"{json.dumps(k)}: {written(v)}" for k, v in value.items()) + "}"
    if isinstance(value, (list, tuple)):
        return "[" + ", ".join(map(written, value)) + "]"
    return number(value)


ABOUT_FILE = {
    "what": "The answers by hand of docs/design/simulation.md, 16.1 and 16.4, as by_hand.py works them. A draft: no bound is set, and nothing reads it yet.",
    "units": "mm, N, MPa, N m, Hz, kg/m3, m/s2. Moments are about the origin unless `about` says otherwise.",
    "faces": "By the names in `shapes`, each found in the kernel's shape by its outward normal, area, and centroid; a curved one by its radius. Normals point out of the body.",
    "loads": "As a study's (1.4): `normal` is into the face, a named face's direction is out of it, and `reversed` turns either round.",
    "floor": "The reference's own relative error: 0 where the formula is the solid's exact answer, null where none is known. Where a smooth case or a frequency is exact, or better than six digits, it's the 0.000005 those digits are read to.",
    "automatic_size": "The greatest element's size under `automatic` (1.5): max(cube root of the volume / 10, root of the area / 50), to the nanometre.",
    "bound": "Null until the step that adds the case sets it from a sound solve (W18). exact: ten times the worst miss. smooth: at most three times the finer mesh's error. theory and published: what the source is out by, its floor, and the mesh's error. singular: no bound, but a rise of 10%.",
}


def whole():
    lines = ["{", '  "about": {']
    lines += [f"    {json.dumps(k)}: {json.dumps(v, ensure_ascii=False)}{',' if k != 'bound' else ''}" for k, v in ABOUT_FILE.items()]
    lines += ["  },", '  "shapes": {']
    for i, (name, shape) in enumerate(sorted(SHAPES.items())):
        lines.append(f"    {json.dumps(name)}: {{")
        keys = [(k, v) for k, v in shape.items() if k != "faces"]
        lines += [f"      {json.dumps(k)}: {written(v)}," for k, v in keys]
        lines.append('      "faces": {')
        faces = sorted(shape["faces"].items())
        lines += [f"        {json.dumps(k)}: {written(v)}{',' if n < len(faces) - 1 else ''}" for n, (k, v) in enumerate(faces)]
        lines += ["      }", "    }" + ("," if i < len(SHAPES) - 1 else "")]
    lines += ["  },", '  "cases": [']
    every = cases()
    assert len({c["name"] for c in every}) == len(every)
    for i, one in enumerate(every):
        lines.append("    {")
        keys = list(one.items())
        for n, (k, v) in enumerate(keys):
            comma = "," if n < len(keys) - 1 else ""
            if k in ("expected", "rows") and v:
                lines.append(f"      {json.dumps(k)}: [")
                lines += [f"        {written(row)}{',' if m < len(v) - 1 else ''}" for m, row in enumerate(v)]
                lines.append(f"      ]{comma}")
            else:
                lines.append(f"      {json.dumps(k)}: {written(v)}{comma}")
        lines.append("    }" + ("," if i < len(every) - 1 else ""))
    return "\n".join([*lines, "  ]", "}", ""])


def main():
    text = whole()
    json.loads(text)
    if sys.argv[1:] == ["--write"]:
        with open(FILE, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        return
    with open(FILE, encoding="utf-8") as f:
        kept = f.read()
    if kept != text:
        was, now = kept.splitlines(), text.splitlines()
        for n, (a, b) in enumerate(zip(was + [""] * (len(now) - len(was)), now + [""] * (len(was) - len(now))), 1):
            if a != b:
                print(f"cases.json:{n}\n  has      {a.strip()}\n  by hand  {b.strip()}")
        sys.exit(1)
    print(f"cases.json is as worked by hand: {len(json.loads(text)['cases'])} cases")


if __name__ == "__main__":
    main()
