"""The answers by hand that a static study is held to (docs/design/simulation.md, 16.1), each worked
from its formula, and `cases.json`, the file that has them.

`python3 by_hand.py` works every value again, and exits 1 if `cases.json` isn't what comes out;
`python3 by_hand.py --write` writes it. The standard library alone, and decimals of 50 digits: no
mesh, no solver, and no number copied from the design, whose own these were compared with after.
crates/silico-simulation/tests/cases.rs reads the file, and says what it does with each part of it.
cases.py's cases are others, for `ccx` alone.

cases.json is protected, as tests/golden is: a change to a value of it, or to a bound, is a change to
what counts as right, and goes in only once it's been approved.

Lengths are in mm, forces in N, stresses in MPa, and moments in N m.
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


def arctan(one_over):
    """The angle whose tangent is 1 / `one_over`, by its series."""
    x = D(1) / one_over
    term, total, n = x, x, 1
    while abs(term) > D(10) ** -60:
        term *= -x * x
        n += 2
        total += term / n
    return total


# Machin's formula.
PI = 4 * (4 * arctan(5) - arctan(239))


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


def reaction(loads, about=(0, 0, 0)):
    """What holds a body against `loads`, each (where its resultant acts, the force): as much force
    and moment the other way."""
    return times(-1, add(*(f for _, f in loads))), times(-1, add(*(moment(at, f, about) for at, f in loads)))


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


# Shapes. Each is one sketch's pad, or a few fused. Its faces are what the kernel's are found by: a
# flat one's outward normal, a curved one's radius, and each one's area and centroid.


def pad(outline, vector, origin=(0, 0, 0), x=(1, 0, 0), y=(0, 1, 0)):
    return {"origin": list(origin), "x": list(x), "y": list(y), "outline": [list(p) if isinstance(p, tuple) else p for p in outline], "vector": list(vector)}


def shape(pads, faces, volume, area, **more):
    """With the design's automatic size (1.5): the greater of the volume's cube root over 10 and the
    area's square root over 50, to the nanometre."""
    size = max(D(volume) ** (D(1) / 3) / 10, D(area).sqrt() / 50)
    return {"pads": pads, "volume": D(volume), "area": D(area), "automatic_size": size.quantize(D("0.000001")), **more, "faces": faces}


def face(normal, area, centre):
    return {"normal": normal, "area": D(area), "centre": centre}


def curved(radius, area, centre):
    return {"radius": radius, "area": D(area), "centre": centre}


def box(x, y, z, at=(0, 0, 0)):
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
    return shape([pad([(0, 0), (x, 0), (x, y), (0, y)], [0, 0, z], at)], faces, x * y * z, 2 * (x * y + y * z + z * x))


def turned(v):
    """`v` turned 30 degrees about (1, 2, 2) / 3 through the origin, by the right hand: a turn's matrix
    is cos I + sin [u]x + (1 - cos) u u^T."""
    axis, c, s = times(D(1) / 3, (1, 2, 2)), D(3).sqrt() / 2, D("0.5")
    return add(times(c, v), times(s, cross(axis, v)), times((1 - c) * dot(axis, v), axis))


def turned_bar():
    bar = box(100, 10, 10)
    along, up, side = turned((1, 0, 0)), turned((0, 1, 0)), turned((0, 0, 1))
    bar["pads"] = [pad([(0, 0), (100, 0), (100, 10), (0, 10)], times(10, side), x=along, y=up)]
    bar["faces"] = {name: {**f, "normal": turned(f["normal"]), "centre": turned(f["centre"])} for name, f in bar["faces"].items()}
    return bar


# The stepped block: two pads, the second on the first's top, so that no face of one lies in a face's plane
# of the other but where they meet, and none is split. Every face has an area of its own.
LOWER, UPPER, FLOOR, TOP = [(0, 0), (72, 0), (42, 40), (0, 40)], [(22, 6), (54, 6), (30, 24), (22, 24)], 18, 33
# A plane of three of its corners: 9x + 12y + 20z = 1218, whose unit normal is (0.36, 0.48, 0.8).
CORNERS = [(54, 6, 33), (42, 40, 18), (30, 24, 33)]
ABOUT = (10, -20, 30)


def stepped():
    """The block, and its centre of mass."""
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
    pads = [pad(LOWER, [0, 0, FLOOR]), pad(UPPER, [0, 0, TOP - FLOOR], [0, 0, FLOOR])]
    facing = flat(CORNERS)[1]
    planes = {"through_corners": facing, "through_corners_reversed": times(-1, facing)}
    return shape(pads, faces, volume, sum(f["area"] for f in faces.values()), planes=planes), centre


def pushes(block, centre_of_mass):
    """Every load the stepped block is given, one at a time: its name, its text, and each resultant."""
    faces, planes = block["faces"], block["planes"]
    ways = [("normal", "normal", None), ("x", "x", [1, 0, 0]), ("y", "y", [0, 1, 0]), ("z", "z", [0, 0, 1])]
    ways += [("face", {"face": "lower_slant"}, faces["lower_slant"]["normal"])]
    ways += [(name.replace("through_corners", "plane"), {"plane": name}, normal) for name, normal in planes.items()]
    rows = []

    def push(name, load, forces):
        for back in (False, True):
            rows.append((name + ("-reversed" if back else ""), {**load, "reversed": back}, [(at, times(-1, f) if back else f) for at, f in forces]))

    for name in sorted(name for name in faces if name != "bottom"):
        f = faces[name]
        push(f"{name}-pressure", {"type": "pressure", "pressure": 2, "faces": [name]}, [(f["centre"], times(-2 * f["area"], f["normal"]))])
        for way, along, direction in ways:
            into = times(-1, f["normal"]) if direction is None else direction
            push(f"{name}-force-{way}", {"type": "force", "force": 1000, "share": "each", "faces": [name], "along": along}, [(f["centre"], times(1000, into))])
    two = ["lower_y0", "upper_slant"]
    areas = sum(faces[name]["area"] for name in two)
    for share in ("each", "total"):
        for way, along, direction in (ways[0], ways[3]):
            forces = []
            for name in two:
                f = faces[name]
                part = D(1000) if share == "each" else 1000 * f["area"] / areas
                forces.append((f["centre"], times(part, direction or times(-1, f["normal"]))))
            push(f"two-faces-{share}-{way}", {"type": "force", "force": 1000, "share": share, "faces": two, "along": along}, forces)
    weight = D(STEEL["density"]) * D(10) ** -9 * block["volume"] * G
    for way, along, direction in ways[1:]:
        push(f"gravity-{way}", {"type": "gravity", "acceleration": G, "along": along}, [(centre_of_mass, times(weight, direction))])
    return sorted(rows, key=lambda row: row[0])


def cylinder(radius, high):
    radius, high = D(radius), D(high)
    end, side = PI * radius**2, 2 * PI * radius * high
    faces = {
        "bottom": face([0, 0, -1], end, [0, 0, 0]),
        "side": curved(radius, side, [0, 0, high / 2]),
        "top": face([0, 0, 1], end, [0, 0, high]),
    }
    return shape([pad([{"circle_about": [0, 0], "radius": radius}], [0, 0, high])], faces, end * high, 2 * end + side)


def quarter(inner, outer, high):
    """A quarter of a pipe about z, from x to y."""
    a, b, high = D(inner), D(outer), D(high)
    end = PI * (b * b - a * a) / 4
    out = 4 * (b**3 - a**3) / (3 * PI * (b * b - a * a))
    faces = {
        # A quarter turn's own centroid is 2r / pi out along each of its two sides.
        "bore": curved(a, PI * a * high / 2, [2 * a / PI, 2 * a / PI, high / 2]),
        "outside": curved(b, PI * b * high / 2, [2 * b / PI, 2 * b / PI, high / 2]),
        "x0": face([-1, 0, 0], (b - a) * high, [0, (a + b) / 2, high / 2]),
        "y0": face([0, -1, 0], (b - a) * high, [(a + b) / 2, 0, high / 2]),
        "z0": face([0, 0, -1], end, [out, out, 0]),
        "z1": face([0, 0, 1], end, [out, out, high]),
    }
    outline = [(b, 0), {"arc_about": [0, 0], "clockwise": False, "to": [0, b]}, (0, a), {"arc_about": [0, 0], "clockwise": True, "to": [a, 0]}]
    return shape([pad(outline, [0, 0, high])], faces, end * high, 2 * end + 2 * (b - a) * high + PI * (a + b) * high / 2)


def sleeved_bar():
    """A bar 20 x 20, 250 long, that a fixture holds on every side, and 50 more of it, 16 x 16, free. The
    free part is set in from the held one's sides so that what's held is whole faces."""
    held, free = box(250, 20, 20), box(50, 16, 16, (250, 2, 2))
    faces = {name: held["faces"][name] for name in ("x0", "y0", "y1", "z0", "z1")}
    faces["step"] = face([1, 0, 0], 400 - 256, [250, 10, 10])
    faces["end"] = free["faces"]["x1"]
    faces.update({f"free_{name}": free["faces"][name] for name in ("y0", "y1", "z0", "z1")})
    return shape(held["pads"] + free["pads"], faces, held["volume"] + free["volume"], sum(f["area"] for f in faces.values()))


def strip_from_block(block, strip):
    """A block, and a strip out of the middle of its side at x1, each given long, wide, and high."""
    (a, w, h), (long, wide, thin) = ((D(v) for v in part) for part in (block, strip))
    block, strip = box(a, w, h), box(long, wide, thin, (a, (w - wide) / 2, (h - thin) / 2))
    faces = {name: block["faces"][name] for name in ("x0", "y0", "y1", "z0", "z1")}
    faces["step"] = face([1, 0, 0], w * h - wide * thin, [a, w / 2, h / 2])
    faces["end"] = strip["faces"]["x1"]
    faces.update({f"strip_{name}": strip["faces"][name] for name in ("y0", "y1", "z0", "z1")})
    return shape(block["pads"] + strip["pads"], faces, block["volume"] + strip["volume"], sum(f["area"] for f in faces.values()))


def plates(deep, *each):
    """Plates `deep` thick on z = 0, side by side, each from its near corner to its far one, fused to one
    body. Each keeps its own faces, named by its place among them (`2z1` is the second's top), but for the
    sides where two meet: there one's whole side is on the others'. A face has its two far corners, `ends`,
    since others are in its plane."""
    pads, faces = [], {}
    for n, ((x0, y0), (x1, y1)) in enumerate(each, 1):
        pads.append(pad([(x0, y0), (x1, y0), (x1, y1), (x0, y1)], [0, 0, deep]))
        for name, one in box(x1 - x0, y1 - y0, deep, (x0, y0, 0))["faces"].items():
            axis, side, (x, y, _) = "xyz".index(name[0]), int(name[1]), one["centre"]
            if axis < 2 and sum(near[0] <= x <= far[0] and near[1] <= y <= far[1] for near, far in each) > 1:
                continue
            ends = [[x0, y0, 0], [x1, y1, deep]]
            ends[1 - side][axis] = ends[side][axis]
            faces[f"{n}{name}"] = {**one, "ends": ends}
    area = sum((x1 - x0) * (y1 - y0) for (x0, y0), (x1, y1) in each)
    return shape(pads, faces, area * deep, sum(f["area"] for f in faces.values()))


BLOCK, BLOCK_CENTRE = stepped()
SHAPES = {
    "bar": box(100, 10, 10),
    "bar_sleeved": sleeved_bar(),
    "bar_turned": turned_bar(),
    "block": box(60, 40, 30),
    "cylinder": cylinder(10, 30),
    "pipe_quarter": quarter(30, 50, 20),
    "plate_by_corner": plates(D("0.1"), ((0, 0), (10, 10)), ((10, 0), (150, 10)), ((0, 10), (150, 120))),
    "plate_fine": box(200, 200, 4),
    "stepped_block": BLOCK,
    "strip_1": box(300, 20, 1),
    "strip_1_far": box(300, 20, 1, (1000, 1000, 1000)),
    "strip_from_block": strip_from_block((100, 100, 60), (50, 30, "0.02")),
    "strip_thinnest": box(300, 12, D("0.3")),
    "strip_too_thin": box(500, 10, D("0.05")),
}


# The cases.

EXACT, SMOOTH, THEORY, PUBLISHED = "exact", "smooth", "theory", "published"
EVERY = "every node"


def on(*faces):
    """The nodes on every one of these faces."""
    return {"on": [list(faces)]}


def says(what, where, value, unit_, formula, source, bound, of=None, kind=None, floor=None, along=None):
    """One expected value. `bound` is a share of the value's largest part, or, where that's nothing or
    next to nothing, of a size stated by hand: `of`, with why it's that."""
    return {
        "what": what, **({"along": along} if along else {}), "where": where, "value": value, "unit": unit_,
        **({"of": list(of)} if of else {}), "formula": formula, "source": source,
        **({"kind": kind} if kind else {}), **({"floor": D(floor)} if floor else {}), "bound": D(bound),
    }


STATICS = "the loads' force and moment, turned round"


def rests(where, loads, bound, of=None, **more):
    """A reaction: its force, and its moment about the origin. `of` has the size of each."""
    force, turning = reaction(loads)
    of = of or (None, None)
    return [
        says("force", where, force, "N", STATICS, "statics", bound, of[0], **more),
        says("moment", where, turning, "N m", STATICS, "statics", bound, of[1], **more),
    ]


def held(name):
    return {"fixture": name}


def fixed(*faces):
    return {"type": "fixed", "faces": list(faces)}


def roller(*faces):
    return {"type": "roller", "faces": list(faces)}


def force(newtons, faces, along, back=False, share="each"):
    return {"type": "force", "force": newtons, "share": share, "faces": list(faces), "along": along, "reversed": back}


CORNER = [roller("x0"), roller("y0"), roller("z0")]
HOOKE = "Hooke's law: a uniform stress satisfies every equation and every face"


def pulled(poisson, load, bound, turn=lambda v: [D(x) for x in v]):
    """A bar in even tension: sigma = F / A, u = sigma L / E, and each side in by nu sigma h / E."""
    material = {"density": None, "elastic_modulus": 210000, "poisson_ratio": D(poisson)}
    stress = D(10000) / 100
    along, side = stress * 100 / 210000, -D(poisson) * stress * 10 / 210000
    a = turn((1, 0, 0))
    tensor = [stress * a[i] * a[j] for i, j in ((0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (2, 0))]
    far, corner = turn((along, side, side)), turn((100, 10, 10))
    out = [
        says("von_mises", EVERY, stress, "MPa", "F / A", HOOKE, bound),
        says("stress", EVERY, tensor, "MPa", "F / A along the bar alone, sigma a a^T", HOOKE, bound),
        says("movement_along", on("x1"), along, "mm", "sigma L / E", HOOKE, bound, along=a),
        says("movement_along", on("y1"), side, "mm", "-nu sigma h / E", HOOKE, bound, along=turn((0, 1, 0))),
        says("movement_along", on("z1"), side, "mm", "-nu sigma h / E", HOOKE, bound, along=turn((0, 0, 1))),
        says("movement", {"at": corner}, far, "mm", "the three, together", HOOKE, bound),
        says("greatest_movement", {"at": corner}, length(far), "mm", "the root of the sum of the three's squares", HOOKE, bound),
        *rests(held("x0"), [(turn((100, 5, 5)), times(10000, a))], bound),
    ]
    push, arm = (10000, "the pull"), (50, "the pull, 5 mm from the bar's side")
    for name in ("y0", "z0"):
        out += rests(held(name), [((0, 0, 0), (0, 0, 0))], bound, (push, arm))
    loads = [force(10000, ["x1"], "normal", True)] if load == "force" else [{"type": "pressure", "pressure": 100, "faces": ["x1"], "reversed": True}]
    return material, loads, out


def cases():
    made = []

    def case(name, row, kind, shape_, material, fixtures, loads, expected, note, **more):
        made.append({"name": name, "row": row, "kind": kind, "shape": shape_, "material": material, "fixtures": fixtures, "loads": loads, **more, "expected": expected, "note": note})

    # The bar.
    for name, poisson, load, bound in (("bar_force", "0.3", "force", "1e-12"), ("bar_pressure", "0.3", "pressure", "1e-12"), ("bar_poisson_0_49", "0.49", "force", "1e-11"), ("bar_poisson_below_0", "-0.3", "force", "1e-12")):
        material, loads, out = pulled(poisson, load, bound)
        note = "Even tension. The greatest movement is the length of all three parts at the far corner, not the 0.0476190 along the bar."
        case(name, "the bar" + ("" if poisson == "0.3" else " at other Poisson's ratios"), EXACT, "bar", material, CORNER, loads, out, note)
    material, loads, out = pulled("0.3", "force", "1e-12", turned)
    note = "The bar turned 30 degrees about (1, 2, 2) / 3 through the origin, by the right hand, so every normal has three parts. Its two side rollers push on nothing."
    case("bar_turned", "the first, turned", EXACT, "bar_turned", material, CORNER, loads, out, note)

    # Its own weight along it: rho g = 8,000e-9 kg/mm^3 x 125,000 m/s^2 = 1 N/mm^3.
    material = {"density": 8000, "elastic_modulus": 210000, "poisson_ratio": D(0)}
    pull = D(8000) * D(10) ** -9 * 125000
    moved = lambda x: pull * (100 * D(x) - D(x) ** 2 / 2) / 210000
    hangs = "statics of what hangs past x; exact with nu = 0"
    out = [says("von_mises", {"at": [x, 5, 10]}, pull * (100 - x), "MPa", "rho g (L - x)", hangs, "2e-14") for x in (25, 50)]
    out += [
        says("highest_stress", on("x0"), pull * 100, "MPa", "rho g L", hangs, "2e-14"),
        says("movement_along", {"at": [50, 5, 10]}, moved(50), "mm", "rho g (L x - x^2 / 2) / E", "the stress over E, summed from the held end", "2e-14", along=[1, 0, 0]),
        says("greatest_movement", on("x1"), moved(100), "mm", "rho g L^2 / 2E", "the same", "2e-14"),
        *rests(held("x0"), [((50, 5, 5), (pull * 10000, 0, 0))], "2e-14"),
    ]
    loads = [{"type": "gravity", "acceleration": 125000, "along": "x", "reversed": False}]
    case("bar_hung", "the same at nu 0 and 8,000 kg/m3", EXACT, "bar", material, CORNER, loads, out, "The movement is a quadratic, which a straight-sided C3D10 holds exactly, and the stress a line.")

    weight = D(7850) * D(10) ** -9 * 10000 * G
    loads = [{"type": "gravity", "acceleration": G, "along": "z", "reversed": True}]
    out = rests(held("x0"), [((50, 5, 5), (0, 0, -weight))], "2e-14")
    case("bar_weight", "the bar under gravity", EXACT, "bar", STEEL, [fixed("x0")], loads, out, "Held by one end, and its weight along -z, so its moment tells too. At a fixed end its stress has no such answer: only the reaction is exact.")

    # The stepped block.
    rows = []
    for name, load, forces in pushes(BLOCK, BLOCK_CENTRE):
        size = sum(length(f) for _, f in forces)
        pushes_, turns = reaction(forces)
        rows.append({"name": name, "load": load, "force": pushes_, "moment": turns, "moment_about": reaction(forces, ABOUT)[1], "of": [size, size * 72 / 1000]})
    in_turn = {
        "about": list(ABOUT), "formula": "-(F, c x F), c the centroid of the face or the body", "source": "statics", "bound": D("2e-14"),
        "of": "each bound is a share of the load, all its faces' together, and for a moment of that at the end of 72 mm, the block's longest side", "rows": rows,
    }
    note = "Fixed on its bottom, one load at a time. The moments are about the origin, and `moment_about` about `about`. All four lower sides share an edge with the held face, so part of a load on one goes straight into the fixture. Exact on any mesh, a flat, straight-edged face's nodal forces keeping its load's force and moment: so a coarse one, for 360 solves."
    case("stepped_block", "a stepped block", EXACT, "stepped_block", STEEL, [fixed("bottom")], None, [], note, size=20, in_turn=in_turn)

    # The same under several at once.
    faces, weight = BLOCK["faces"], lambda acceleration: D(STEEL["density"]) * D(10) ** -9 * BLOCK["volume"] * acceleration
    loads = [
        force(300, ["lower_slant"], "normal"),
        {"type": "pressure", "pressure": D("0.5"), "faces": ["ledge"], "reversed": False},
        force(500, ["upper_x0"], "x"),
        force(500, ["lower_x0"], "x", True),
        {"type": "gravity", "acceleration": 1000, "along": "y", "reversed": True},
        {"type": "gravity", "acceleration": 2000, "along": "z", "reversed": False},
    ]
    out = rests(held("bottom"), [
        (faces["lower_slant"]["centre"], times(-300, faces["lower_slant"]["normal"])),
        (faces["ledge"]["centre"], (0, 0, D("-0.5") * faces["ledge"]["area"])),
        (faces["upper_x0"]["centre"], (500, 0, 0)),
        (faces["lower_x0"]["centre"], (-500, 0, 0)),
        (BLOCK_CENTRE, (0, -weight(1000), 0)),
        (BLOCK_CENTRE, (0, 0, weight(2000))),
    ], "2e-14")
    note = "Every other case has one load, or one at a time, so a load lost among several, or added wrongly, would pass them all, and the balance too, since it would be wrong the same way twice. Here leaving one out, doubling it, or turning it round changes the force by at least 300 N. No load of a study is a moment: the two forces along x are one, of 8.6 N m, which push it no way between them, so that leaving out both changes the moment alone."
    case("stepped_block_together", "the stepped block under six loads at once", EXACT, "stepped_block", STEEL, [fixed("bottom")], loads, out, note, size=20)

    # `total` over a curved face and a flat one.
    side, top = (SHAPES["cylinder"]["faces"][name]["area"] for name in ("side", "top"))
    share = [700 * side / (side + top), 700 * top / (side + top)]
    pushed, turns = reaction([((0, 0, 15), (share[0], 0, 0)), ((0, 0, 30), (share[1], 0, 0))])
    out = [
        says("share", {"face": "side"}, [share[0], 0, 0], "N", "F x 2 pi r h / (2 pi r h + pi r^2) = F x 2h / (2h + r)", "the areas by hand", "1e-14"),
        says("share", {"face": "top"}, [share[1], 0, 0], "N", "F x r / (2h + r)", "the areas by hand", "1e-14"),
        says("force", held("bottom"), pushed, "N", "the load, turned round", "statics", "1e-14"),
        says("moment", held("bottom"), turns, "N m", "-(600 x 15 + 100 x 30) about y", "statics", "5e-6", kind=SMOOTH, floor="0.000005"),
    ]
    note = "The shares and the reaction's force are exact on any mesh. The moment isn't: where a curved face's weights act is the mesh's (the design's 2.1). Shared half and half it would be -15.75 N m."
    case("cylinder_total", "`total` over a cylinder's side and a flat face", EXACT, "cylinder", STEEL, [fixed("bottom")], [force(700, ["side", "top"], "x", share="total")], out, note)

    # The cantilever: PL^3/3EI and PL/kGA with k = 5/6, and the turn of its end, PL^2/2EI.
    material = {"density": None, "elastic_modulus": 210000, "poisson_ratio": D(0)}
    young, second = D(210000), D(10) ** 4 / 12
    tip = 1000 * D(100) ** 3 / (3 * young * second) + 1000 * D(100) / (D(5) / 6 * young / 2 * 100)
    slope = 1000 * D(100) ** 2 / (2 * young * second)
    at = lambda x: 1000 * (100 - D(x)) * 5 / second
    beam = "Timoshenko's beam, k = 5/6"
    down = [force(1000, ["x1"], "z", True)]
    out = [
        says("movement_along", {"at": [100, 5, 5]}, -tip, "mm", "-(P L^3 / 3EI + P L / kGA)", beam, "2e-4", along=[0, 0, 1]),
        says("greatest_movement", {"on": [["x1", "z0"], ["x1", "z1"]]}, (tip**2 + (slope * 5) ** 2).sqrt(), "mm", "the root of the tip's square and of (P L^2 / 2EI) h / 2 squared, along x", beam, "2e-4"),
        *rests(held("x0"), [((100, 5, 5), (0, 0, -1000))], "5e-14", kind=EXACT),
    ]
    note = "The solid, by spectral elements that aren't in this folder, moves 1.916111 at the end face's middle (0.004% under), 1.916372 along its two edges (0.009% over), and 1.921705 in all there."
    case("cantilever_tip", "a cantilever", THEORY, "bar", material, [fixed("x0")], down, out, note)
    out = [says("stress_along", {"at": [x, 5, 10]}, at(x), "MPa", "P (L - x) c / I", "beam theory; exact away from both ends", bound, floor="0.00001", along=[1, 0, 0]) for x, bound in ((10, "7e-5"), (50, "1e-5"))]
    out += [says("von_mises", {"at": [10, 5, 10]}, at(10), "MPa", "the same: nothing else acts on the top", "beam theory", "6e-5", floor="0.00001")]
    note = "With nu = 0 the wall stops nothing from thinning, and what it does to the shear dies out as e^(-3.7488 x / c), 0.00055 of itself one depth away. Spectral elements that aren't in this folder have 539.9955 there, 0.0008% under."
    case("cantilever_one_depth", "the same, one depth from the root", SMOOTH, "bar", material, [fixed("x0")], down, out, note)

    # The pipe. sigma_r and sigma_theta add to the same everywhere, so it thins evenly and nothing acts along z.
    a, b, p, young, poisson = D(30), D(50), D(1), D(210000), D("0.3")
    k = p * a * a / (b * b - a * a)
    hoop, radial = (lambda r: k * (1 + b * b / (r * r))), (lambda r: k * (1 - b * b / (r * r)))
    mises = lambda r: (((hoop(r) - radial(r)) ** 2 + radial(r) ** 2 + hoop(r) ** 2) / 2).sqrt()
    out_by = lambda r: r / young * (hoop(r) - poisson * radial(r))
    shorter = poisson * 2 * k / young * 20
    lame = "Lame's thick cylinder, its ends free: exact for the solid, since sigma_r + sigma_theta is even"
    six = {"floor": "0.000005"}
    bore, outside = on("bore"), on("outside")
    side = (p * a * 20, "the pressure's push on either cut")
    out = [
        says("hoop_stress", bore, hoop(a), "MPa", "p (b^2 + a^2) / (b^2 - a^2)", lame, "0.0019", **six),
        says("radial_stress", bore, radial(a), "MPa", "-p", lame, "0.009", **six),
        says("von_mises", bore, mises(a), "MPa", "sqrt(((s_t - s_r)^2 + s_r^2 + s_t^2) / 2)", lame, "0.0029", **six),
        says("highest_stress", bore, mises(a), "MPa", "the same: it falls all the way out", lame, "4.5e-4", **six),
        says("hoop_stress", outside, hoop(b), "MPa", "2 p a^2 / (b^2 - a^2)", lame, "4.6e-4", **six),
        says("movement_outward", bore, out_by(a), "mm", "(a / E) (s_t - nu s_r)", lame, "4e-5", **six),
        says("movement_outward", outside, out_by(b), "mm", "(b / E) s_t", lame, "1e-5", **six),
        says("movement_along", on("z1"), -shorter, "mm", "-nu (s_r + s_t) L / E", lame, "1.4e-4", along=[0, 0, 1], **six),
        says("greatest_movement", on("bore", "z1"), (out_by(a) ** 2 + shorter**2).sqrt(), "mm", "the root of the outward's and z's squares", lame, "7e-6", **six),
        says("force", held("x0"), [-p * a * 20, 0, 0], "N", "-p a L, the pressure on the bore as seen along x", "statics; exact on any mesh, as the bore's four edges lie in the planes they should", "5e-14", kind=EXACT),
        says("force", held("y0"), [0, -p * a * 20, 0], "N", "-p a L", "statics", "5e-14", kind=EXACT),
        says("force", held("z0"), [0, 0, 0], "N", "nothing acts along z", "statics", "5e-14", of=side, kind=EXACT),
        says("moment", "every fixture", [p * a * 200 / 1000, -p * a * 200 / 1000, 0], "N m", "(p a L^2 / 2, -p a L^2 / 2, 0): the push passes through the axis at half the height", "statics", "5e-6", **six),
    ]
    note = "A quarter, on rollers on its two cuts and one end. With a roller on both ends it would be another answer (plane strain)."
    case("pipe", "a thick cylinder", SMOOTH, "pipe_quarter", {**material, "poisson_ratio": poisson}, CORNER, [{"type": "pressure", "pressure": 1, "faces": ["bore"], "reversed": False}], out, note)

    # NAFEMS.
    out = [says("stress_along", {"at": [2000, 0, 300]}, D("-5.38"), "MPa", "none: a published figure", "NAFEMS LE10 (The Standard NAFEMS Benchmarks, TNSB, Rev. 3, October 1990), as the Abaqus Benchmarks Manual 6.9, 4.2.10, cites it", "1e-2", along=[0, 1, 0])]
    note = "Between the ellipses (x/2000)^2 + (y/1000)^2 = 1 and (x/3250)^2 + (y/2750)^2 = 1, x and y at least 0, from z = -300 to 300; 1 MPa down on the top. Held: y on y = 0; x on x = 0; x and y on the outer face; z along that face's line at z = 0. No study can hold it so: x and y but not z over a curved face, and one line of it. Nor would a user want the line, which holds less the finer it's meshed. So this is the deck, the solve, and the stress alone, below the road, with no shape, fixtures, or loads here. The bound is this mesh's own miss, 0.68% (-5.4165 against -5.38), rounded up to 1%. The mesh has 23,275 nodes and 15,552 elements, finer towards the point; on the line, 49 nodes 3.75 to 208 mm apart, and beside it cells 92 and 100 mm high. Another mesh needs a bound of its own, since -5.38 is one mesh's figure: a line can't hold a solid, and gives more the finer the mesh is beside it. The stress has a limit, but nears it as 1 over the logarithm of that fineness, so no mesh gets there. With the cells beside the line alone halved 1, 3, and 7 times, ccx gives -5.405, -5.382, and -5.339. A mesh that's coarse at the point falls short for its own reason: an even one of 12 elements across gives -5.267, which this bound refuses."
    case("nafems_le10", "NAFEMS LE10", PUBLISHED, None, {"density": None, "elastic_modulus": 210000, "poisson_ratio": poisson}, None, None, out, note)

    # Thin parts, and what holds one.
    thin = [
        ("thin_block", "block", 1000, [fixed("x0")], "x1", "the stout one the others are set against", None, "1e-14"),
        ("thin_strip_1", "strip_1", D("0.1"), [fixed("x0")], "x1", "300 times as long as deep", None, "2e-12"),
        ("thin_strip_1_far", "strip_1_far", D("0.1"), [fixed("x0")], "x1", "the same, its corner at (1000, 1000, 1000)", None, "5e-9"),
        ("thin_strip_thinnest", "strip_thinnest", D("0.01"), [fixed("x0")], "x1", "1,000 times as long as deep. As first solved its reactions are only good to 1.4e-5", None, "2e-9"),
        ("thin_bar_sleeved", "bar_sleeved", 100, [fixed("x0", "y0", "y1", "z0", "z1")], "end", "held on every side for 250 of its 300", None, "1e-13"),
        ("thin_plate_200000_nodes", "plate_fine", 100, [fixed("x0")], "x1", "of at least 200,000 nodes, at this size. A plate and not a block, since a block of so many needs more memory than half a hosted runner's 16 GB", 2, "1e-12"),
        ("thin_strip_from_block", "strip_from_block", D("0.001"), [fixed("z0")], "end", "a strip 2,500 times as long as deep, out of the side of a block held by its base. As first solved, forces in the block miss their loads by nine times what an answer that's given may, which is rounding and no fault. It's corrected by 1.1% and then by 0.011%", 20, "2e-5"),
        ("thin_strip_refused", "strip_too_thin", D("0.00001"), [fixed("x0")], "x1", "10,000 times as long as deep: by a beam's formula its end goes down 19.05 mm, and corrected twice its answer is still changing by 59%, so there's no reaction to say", None, None),
    ]
    for name, shape_, newtons, fixtures, end, what, size, bound in thin:
        centre = SHAPES[shape_]["faces"][end]["centre"]
        refused = name.endswith("refused")
        out = [] if refused else rests("every fixture", [(centre, (0, 0, -D(newtons)))], bound)
        more = {"size": size} if size else {}
        more.update({"refused": "the arithmetic can't carry this solve: after two corrections its answer is still changing by"} if refused else {})
        case(name, "what rounding does to a thin part", EXACT, shape_, {**material, "poisson_ratio": D("0.3")}, fixtures, [force(newtons, [end], "z", True)], out, "One end fixed and the other pushed down: " + what + ".", **more)
    long, wide, deep, newtons, young = D(300), D(12), D("0.3"), D("0.01"), D(210000)
    down = newtons * long**3 / (3 * young * wide * deep**3 / 12) + 6 * newtons * long / (5 * young / 2 * wide * deep)
    source = "beam theory, with shear: at a Poisson's ratio of 0 the held end resists nothing it leaves out. What's left is the mesh's own error, h^2 / (4 L^2) for elements in each of which the bend is even: 8.2e-6 for the 175 along the strip"
    end = (long, wide / 2, deep / 2)
    out = [
        says("movement_along", {"at": list(end)}, -down, "mm", "-F L^3 / (3 E I) - 6 F L / (5 G A)", source, "1e-5", along=[0, 0, 1]),
        *rests("every fixture", [(end, (0, 0, -newtons))], "1e-7", kind=EXACT),
    ]
    note = "One end fixed and the other pushed down: 1,000 times as long as deep. As first solved its end is some 5e-5 off, five times the bound. Corrected once, it's as good as its mesh."
    case("thin_strip_corrected", "what rounding does to a thin part", THEORY, "strip_thinnest", {**material, "poisson_ratio": 0}, [fixed("x0")], [force(newtons, ["x1"], "z", True)], out, note)
    pressure, thin = 100, D("0.1")
    down = pressure * thin / 210000
    pressed = ["1z1", "2z0", "2z1", "3z0", "3z1"]
    out = [
        says("von_mises", EVERY, pressure, "MPa", "p", HOOKE, "5e-8"),
        says("stress", EVERY, [0, 0, -pressure, 0, 0, 0], "MPa", "-p through the plate, and nothing along it", HOOKE, "5e-8"),
        says("movement", {"at": [150, 120, thin]}, [0, 0, -down], "mm", "-p t / E", HOOKE, "5e-8"),
        says("greatest_movement", {"on": [["1z1"], ["2z1"], ["3z1"]]}, down, "mm", "p t / E, the same all over the top", HOOKE, "5e-8"),
        *rests(held("1z0"), [((5, 5, thin), (0, 0, -pressure * 100))], "5e-8"),
    ]
    note = "A plate 1,900 times as long as deep, fixed under 10 mm of one corner and pressed evenly on both its faces, by 1,800,000 N down and 1,790,000 N up. With nu = 0 it's squeezed and nothing else. By the loads' nearest doubles alone, what a solve misses would leave its far corner bent."
    case("thin_plate_by_corner", "what rounding does to a thin part", EXACT, "plate_by_corner", {**material, "poisson_ratio": 0}, [fixed("1z0")], [{"type": "pressure", "pressure": pressure, "faces": pressed, "reversed": False}], out, note, size=6)
    return sorted(made, key=lambda c: c["name"])


# Writing. Every number is a decimal in full, or, where that doesn't end, to 17 digits, which name one
# double.


def number(value):
    if isinstance(value, int):
        return str(value)
    value = +value
    if abs(value) < D(10) ** -35:
        return "0"
    last = value.adjusted() - 16
    short = value.quantize(D(1).scaleb(last)) if value.normalize().as_tuple().exponent < last else value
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
    "what": "The answers by hand of docs/design/simulation.md, 16.1, as by_hand.py works them; crates/silico-simulation/tests/cases.rs holds the whole road beneath the document to them.",
    "units": "mm, N, MPa, N m, kg/m3, m/s2. Moments are about the origin, but `moment_about`.",
    "faces": "By the names in `shapes`, each found in the kernel's shape by its outward normal or its radius, its area, and its centroid. `ends`, a face's two far corners, is given where others are in its plane, for the mesh to be put on the right one.",
    "loads": "As a study's (1.4), but that a face is by its name here and a plane by its normal in `planes`: `normal` is into the face, a named face's direction is out of it, and `reversed` turns either round.",
    "size": "The greatest element's size where a case states one; else its shape's `automatic_size`: max(cube root of the volume / 10, root of the area / 50), to the nanometre.",
    "where": "`every node`: the worst of them all. `on`: every node on all the faces of any one list, or, of a greatest value, that its place is such a node. `at`: at this point of the skin, by the shape functions of the facet it's in, or, of a greatest value, its place. `fixture`: the one that holds this face.",
    "kind": "How a case is judged (section 16), and any row of it that has none of its own. exact: on one mesh. theory and published: on one mesh too, within the source's own error and the mesh's. smooth: at the case's size and at half of it, the finer within `bound`, and its error at most half the coarser's unless the coarser is within ten times `floor`.",
    "floor": "The reference's own relative error, or that of the six digits a result is shown to.",
    "bound": "The most a value may miss by, as a share of its own largest part, or of `of` where that's given, a size stated by hand with why. An exact one's is ten times the worst miss of a sound solve, on Linux and macOS both but for `thin_plate_200000_nodes`, which is run on Linux alone, its first digit up to 1, 2, or 5. A smooth one's is at most three times the finer mesh's error, or its floor where that's greater. A theory's or a published one's is the source's own error and the mesh's.",
}


def whole():
    lines = ["{", '  "about": {']
    about = list(ABOUT_FILE.items())
    lines += [f"    {json.dumps(k)}: {json.dumps(v, ensure_ascii=False)}{',' if n < len(about) - 1 else ''}" for n, (k, v) in enumerate(about)]
    lines += ["  },", '  "shapes": {']
    for i, (name, one) in enumerate(sorted(SHAPES.items())):
        lines.append(f"    {json.dumps(name)}: {{")
        lines += [f"      {json.dumps(k)}: {written(v)}," for k, v in one.items() if k != "faces"]
        lines.append('      "faces": {')
        faces = sorted(one["faces"].items())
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
            if k == "expected" and v:
                lines.append(f"      {json.dumps(k)}: [")
                lines += [f"        {written(row)}{',' if m < len(v) - 1 else ''}" for m, row in enumerate(v)]
                lines.append(f"      ]{comma}")
            elif k == "in_turn":
                lines.append(f"      {json.dumps(k)}: {{")
                lines += [f"        {json.dumps(a)}: {written(b)}," for a, b in v.items() if a != "rows"]
                lines.append('        "rows": [')
                lines += [f"          {written(row)}{',' if m < len(v['rows']) - 1 else ''}" for m, row in enumerate(v["rows"])]
                lines += ["        ]", f"      }}{comma}"]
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
