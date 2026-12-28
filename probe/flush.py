# Temporary: documents with faces meant to be flush but off by rounding, as Silico makes them.
#   python3 -I flush.py DIR       writes DIR/NAME.silico and DIR/manifest.json
#   python3 -I flush.py DIR ten   the ten typed ones that go wrong, and each with its numbers to
#                                 a nanometre and, where a sketch has them, in full
# A length is an expression, which its field rounds to a nanometre ("6"), or a number typed to
# 4 or 3 decimals; a sketch's coordinate is a full double ("full") or rounded alike. The
# manifest has each boolean a document makes, in order: its volume by hand, from the numbers as
# the document holds them, the area of the faces that meet, and how far apart they are.
import json, math, os, random, sys
from fractions import Fraction

out = sys.argv[1]
os.makedirs(out, exist_ok=True)
pi = math.pi
manifest = {}


def nm(x):
    return round(Fraction(x) * 10**6) / 10**6


class Doc:
    def __init__(self, size, places):
        self.size, self.places, self.features, self.made = size, places, [], []

    # A length: `text` over L where the field is to round it, else the number as typed.
    def long(self, text, share):
        x = self.size * share
        if self.places in ("full", "6"):
            return "=" + text, nm(x)
        v = round(x, int(self.places))
        return v, v

    # A sketch's coordinate.
    def at(self, x):
        v = x if self.places == "full" else round(x, int(self.places))
        return v + 0.0 if v else 0.0

    def add(self, id, type, **fields):
        self.features.append(dict(id=id, type=type, v=1, name=id, **fields))
        return id

    def box(self, id, position, sides):
        return self.add(id, "box", position=position, length=sides[0], width=sides[1], height=sides[2])

    def sketch(self, id, plane, points=(), closed=True, circle=None):
        p = [dict(id="pa%06d" % (n + 1), x=x, y=y, construction=False) for n, (x, y) in enumerate(points)]
        lines, circles = [], []
        if closed and p:
            lines = [dict(id="na%06d" % (n + 1), **{"from": p[n]["id"], "to": p[(n + 1) % len(p)]["id"]}, construction=False)
                     for n in range(len(p))]
        if circle:
            p = [dict(id="pa000001", x=circle[0], y=circle[1], construction=False)]
            circles = [dict(id="ca000001", center="pa000001", radius=circle[2], construction=False)]
        return self.add(id, "sketch", plane=plane, points=p, lines=lines, circles=circles, arcs=[], constraints=[])

    def pad(self, id, sketch, length, base=None, reversed=False):
        more = {"base": base} if base else {}
        return self.add(id, "pad", sketch=sketch, extent=dict(type="one_side", length=length, reversed=reversed), **more)

    # That feature `id` makes a boolean `op`, its volume by hand `volume`.
    def makes(self, id, op, volume, area, gap):
        self.made.append(dict(feature=id, op=op, volume=volume, area=area, gap=abs(gap)))

    def write(self, family, what):
        name = "%s-%s-%s-%s" % (family, what, ("%g" % self.size).replace(".", "p"), self.places)
        assert name not in manifest, name
        with open(os.path.join(out, name + ".silico"), "w") as f:
            json.dump(dict(silico=1, units=dict(length="mm", resolution="1nm"), naming=11,
                           parameters=[dict(name="L", kind="length", value=self.size)], features=self.features), f, indent=1)
        manifest[name] = dict(family=family, what=what, size=self.size, places=self.places, made=self.made)


# Boxes with their sides on whole nanometres, so their volumes are exact: a tree of ("f" | "k"
# | "c", left, right), or a box (x0, x1, y0, y1, z0, z1).
def volume(tree):
    boxes = []

    def leaves(t):
        if isinstance(t[0], str):
            leaves(t[1]), leaves(t[2])
        else:
            boxes.append(t)

    whole = {}

    def counted(t):
        if isinstance(t[0], str):
            return (t[0], counted(t[1]), counted(t[2]))
        return whole.setdefault(t, tuple(round(Fraction(x) * 10**6) for x in t))

    tree = counted(tree)
    leaves(tree)
    cuts = [sorted({x for b in boxes for x in b[2 * k : 2 * k + 2]}) for k in range(3)]

    def holds(t, p):
        if isinstance(t[0], str):
            a, b = holds(t[1], p), holds(t[2], p)
            return a or b if t[0] == "f" else a and not b if t[0] == "k" else a and b
        return all(2 * t[2 * k] < p[k] < 2 * t[2 * k + 1] for k in range(3))

    total = 0
    for x0, x1 in zip(cuts[0], cuts[0][1:]):
        for y0, y1 in zip(cuts[1], cuts[1][1:]):
            for z0, z1 in zip(cuts[2], cuts[2][1:]):
                if holds(tree, (x0 + x1, y0 + y1, z0 + z1)):
                    total += (x1 - x0) * (y1 - y0) * (z1 - z0)
    return float(Fraction(total, 10**18))


def area_of(points):
    return 0.5 * abs(sum(x0 * y1 - x1 * y0 for (x0, y0), (x1, y1) in zip(points, points[1:] + points[:1])))


# Of two convex outlines, counter-clockwise, what both hold.
def shared(first, second):
    held = list(first)
    for (x0, y0), (x1, y1) in zip(second, second[1:] + second[:1]):
        side = lambda p: (x1 - x0) * (p[1] - y0) - (y1 - y0) * (p[0] - x0)
        kept = []
        for p, q in zip(held, held[1:] + held[:1]):
            u, v = side(p), side(q)
            if u >= 0:
                kept.append(p)
            if (u > 0) != (v > 0) and u != v:
                kept.append((p[0] + (q[0] - p[0]) * u / (u - v), p[1] + (q[1] - p[1]) * u / (u - v)))
        held = kept
        if len(held) < 3:
            return []
    return held


# The area of an outline inside the circle of radius r about the origin.
def in_disc(points, r):
    total = 0.0
    for (x0, y0), (x1, y1) in zip(points, points[1:] + points[:1]):
        dx, dy = x1 - x0, y1 - y0
        a, b, c = dx * dx + dy * dy, x0 * dx + y0 * dy, x0 * x0 + y0 * y0 - r * r
        cuts = [0.0, 1.0]
        if a > 0 and b * b > a * c:
            root = math.sqrt(b * b - a * c)
            cuts += [t for t in ((-b - root) / a, (-b + root) / a) if 0 < t < 1]
        cuts.sort()
        for t0, t1 in zip(cuts, cuts[1:]):
            (px, py), (qx, qy), (mx, my) = ((x0 + t * dx, y0 + t * dy) for t in (t0, t1, 0.5 * (t0 + t1)))
            cross = px * qy - py * qx
            total += 0.5 * (cross if math.hypot(mx, my) <= r else r * r * math.atan2(cross, px * qx + py * qy))
    return abs(total)


def turned(points, angle):
    c, s = math.cos(angle), math.sin(angle)
    return [(x * c - y * s, x * s + y * c) for x, y in points]


OPS = (("f", "fuse"), ("k", "cut"), ("c", "common"))


# Each of the three on a pair of boxes of its own.
def three(d, first, second, area, gap):
    a, b = [], []
    for n, (op, word) in enumerate(OPS):
        for (id, (position, sides)) in (("b000000%d" % (2 * n + 1), first), ("b000000%d" % (2 * n + 2), second)):
            d.box(id, [p[0] for p in position], [s[0] for s in sides])
        a, b = (tuple(v for p, s in zip(position, sides) for v in (p[1], p[1] + s[1])) for position, sides in (first, second))
        id = d.add(op + "0000001", word, base="b000000%d" % (2 * n + 1), tool="b000000%d" % (2 * n + 2))
        d.makes(id, op, volume((op, a, b)), area, gap)


SPLITS = {"thirds": (1, 1, 2, 1, 3), "sevenths": (2, 3, 5, 2, 7), "elevenths": (3, 5, 8, 3, 11)}


def part(d, k, n):
    return d.long("L * %d / %d" % (k, n) if k != 1 else "L / %d" % n, k / n)


# A box from p/n to p/n + q/n, and one from (p + q)/n: end to end.
def butt(size, places, what):
    d = Doc(size, places)
    p, q, r, t, n = SPLITS[what]
    zero = (0, 0.0)
    a = ([part(d, p, n), zero, zero], [part(d, q, n), part(d, 3, 5), part(d, 2, 5)])
    b = ([part(d, r, n), zero, zero], [part(d, t, n), part(d, 3, 5), part(d, 2, 5)])
    if what != "thirds":
        b = ([part(d, r, n), part(d, 1, 10), part(d, 1, 10)], [part(d, t, n), part(d, 3, 10), part(d, 1, 5)])
    three(d, a, b, b[1][1][1] * b[1][2][1], b[0][0][1] - a[0][0][1] - a[1][0][1])
    d.write("butt", what)


# Overlapping in x, and their tops level; with `corner`, a side level too.
def level(size, places, what):
    d = Doc(size, places)
    p, q, r, _, n = SPLITS[what]
    zero = (0, 0.0)
    corner = what == "elevenths"
    a = ([zero, zero, zero], [part(d, 1, 1), part(d, 2, 3) if corner else part(d, 3, 5), part(d, r, n)])
    side = (part(d, 1, 3), part(d, 1, 3)) if corner else (part(d, 1, 5), part(d, 1, 5))
    b = ([part(d, 1, 2), side[0], part(d, p, n)], [part(d, 1, 1), side[1], part(d, q, n)])
    gaps = [b[0][2][1] + b[1][2][1] - a[1][2][1]]
    if corner:
        gaps.append(side[0][1] + side[1][1] - a[1][1][1])
    three(d, a, b, size * size, max(map(abs, gaps)))
    d.write("level", what)


def rect(d, x0, y0, x1, y1):
    x0, y0, x1, y1 = (d.at(v * d.size) for v in (x0, y0, x1, y1))
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


def slab(points, z0, z1):
    return (points[0][0], points[2][0], points[0][1], points[2][1], z0, z1)


TOP = "%s.pad.Face(G %s.sketch.Face1)"


# Two pads, the second on the first's top, and a neighbour as high as both together.
def neighbour(size, places, what, op):
    d = Doc(size, places)
    r1 = rect(d, 0, 0, 1, 0.6)
    r2 = r1 if what == "same" else rect(d, 0.1, 0.1, 0.8, 0.5)
    r3 = rect(d, 0.5, 0.2, 1.4, 0.4)
    third, both = part(d, 1, 3), part(d, 2, 3)
    d.sketch("s0000001", "xy", r1)
    d.pad("p0000001", "s0000001", third[0])
    d.sketch("s0000002", dict(face=TOP % ("p0000001", "s0000001"), x="+x", reversed=False), r2)
    d.pad("p0000002", "s0000002", third[0], base="p0000001")
    a = ("f", slab(r1, 0, third[1]), slab(r2, third[1], 2 * third[1]))
    d.makes("p0000002", "f", volume(a), area_of(r2), 0)
    d.sketch("s0000003", "xy", r3)
    if op == "f":
        d.pad("p0000003", "s0000003", both[0], base="p0000002")
        id = "p0000003"
    else:
        d.pad("p0000003", "s0000003", both[0])
        id = d.add(op + "0000001", dict(OPS)[op], base="p0000002", tool="p0000003")
    d.makes(id, op, volume((op, a, slab(r3, 0, both[1]))), area_of(r3), both[1] - 2 * third[1])
    d.write("neighbour", what + "-" + dict(OPS)[op])


# Two pads of one outline, and a pocket from the top as deep as both, or down to the joint.
def pocket(size, places, what):
    d = Doc(size, places)
    p, q, r = {"through": (1, 1, 2), "joint": (1, 1, 1), "sevenths": (2, 3, 5)}[what]
    n = 7 if what == "sevenths" else 3
    r1, r3 = rect(d, 0, 0, 1, 0.6), rect(d, 0.3, 0.2, 0.7, 0.4)
    low, high, deep = part(d, p, n), part(d, q, n), part(d, r, n)
    d.sketch("s0000001", "xy", r1)
    d.pad("p0000001", "s0000001", low[0])
    d.sketch("s0000002", dict(face=TOP % ("p0000001", "s0000001"), x="+x", reversed=False), r1)
    d.pad("p0000002", "s0000002", high[0], base="p0000001")
    top = low[1] + high[1]
    a = ("f", slab(r1, 0, low[1]), slab(r1, low[1], top))
    d.makes("p0000002", "f", volume(a), area_of(r1), 0)
    d.sketch("s0000003", dict(face=TOP % ("p0000002", "s0000002"), x="+x", reversed=False), r3)
    d.add("k0000001", "pocket", base="p0000002", sketch="s0000003", extent=dict(type="one_side", length=deep[0], reversed=False))
    d.makes("k0000001", "k", volume(("k", a, slab(r3, top - deep[1], top))), area_of(r3), (top - deep[1]) - (low[1] if what == "joint" else 0))
    d.write("pocket", what)


def turned_plane(d, angle):
    # Its normal is (sin, -cos, 0), and the line at `angle` from +X lies in it.
    return d.add("w0000001", "plane", method={"type": "angle", "from": "xz", "hinge": "z", "angle": angle}, reversed=False)


def tilted(d, angle):
    c, s = math.cos(math.radians(angle)), math.sin(math.radians(angle))
    size = d.size
    corner = lambda t, w: (d.at(size * (t * c - w * s)), d.at(size * (t * s + w * c)))
    # Counter-clockwise, its first side on the plane.
    points = [corner(0.2, 0), corner(1, 0), corner(1, 0.5), corner(0.2, 0.5)]
    return points, max(abs(x * s - y * c) for x, y in points[:2])


# A block with a side on a tilted plane, mirrored about it.
def mirrored(size, places, angle):
    d = Doc(size, places)
    turned_plane(d, angle)
    points, off = tilted(d, angle)
    high = part(d, 1, 3)
    d.sketch("s0000001", "xy", points)
    d.pad("p0000001", "s0000001", high[0])
    d.add("m0000001", "mirror", base="p0000001", copies=dict(type="solid"), plane="w0000001")
    level = turned(points, -math.radians(angle))
    level = turned([(x, -y) for x, y in reversed(level)], math.radians(angle))
    both = area_of(shared(points, level) or [(0, 0)])
    d.makes("m0000001", "f", (2 * area_of(points) - both) * high[1], 0.8 * size * high[1], 2 * off)
    d.write("mirrored", ("%g" % angle).replace(".", "p"))


def on_plane(d, plane, points, high, gap, y0, y1, into, angle, away):
    # A pad on the tilted plane, away from the block or into it.
    r2 = [(d.at(0.1 * high[1]), d.at(y0 * d.size)), (d.at(0.8 * high[1]), d.at(y0 * d.size)),
          (d.at(0.8 * high[1]), d.at(y1 * d.size)), (d.at(0.1 * high[1]), d.at(y1 * d.size))]
    deep = part(d, 3, 10)
    d.sketch("s0000001", "xy", points)
    d.sketch("s0000002", dict(feature=plane, x="+z", reversed=False), r2)
    # The two from above: the plane is `away` along (sin, -cos), and the sketch's y runs back
    # along the line at `angle`.
    c, s = math.cos(math.radians(angle)), math.sin(math.radians(angle))
    end = -deep[1] if into else deep[1]
    pad = [((away + w) * s - y * c, -(away + w) * c - y * s)
           for y, w in ((r2[0][1], 0), (r2[2][1], 0), (r2[2][1], end), (r2[0][1], end))]
    if sum(x0 * y1 - x1 * y0 for (x0, y0), (x1, y1) in zip(pad, pad[1:] + pad[:1])) < 0:
        pad.reverse()
    tall = r2[1][0] - r2[0][0]
    solid, tool = area_of(points) * high[1], area_of(r2) * deep[1]
    both = area_of(shared(points, pad) or [(0, 0)]) * tall
    for n, (op, word) in enumerate(OPS):
        a, b = "p000000%d" % (2 * n + 1), "p000000%d" % (2 * n + 2)
        d.pad(a, "s0000001", high[0])
        d.pad(b, "s0000002", deep[0], reversed=into)
        id = d.add(op + "0000001", word, base=a, tool=b)
        want = {"f": solid + tool - both, "k": solid - both, "c": both}[op]
        d.makes(id, op, want, area_of(r2), gap)


def tilted_pad(size, places, angle, into):
    d = Doc(size, places)
    turned_plane(d, angle)
    points, off = tilted(d, angle)
    high = part(d, 1, 3)
    on_plane(d, "w0000001", points, high, off, -0.8, -0.35, into, angle, 0.0)
    d.write("tilted", ("%g" % angle).replace(".", "p") + ("-into" if into else "-out"))


# A right triangle, and a plane put on its long side at L * sqrt(2) / 2.
def long_side(size, places, into):
    d = Doc(size, places)
    turned_plane(d, 135)
    away = d.long("L * sqrt(2) / 2", math.sqrt(2) / 2)
    d.add("w0000002", "plane", method={"type": "offset", "from": "w0000001", "distance": away[0]}, reversed=False)
    points = [(0.0, 0.0), (size, 0.0), (0.0, size)]
    high = part(d, 1, 3)
    on_plane(d, "w0000002", points, high, away[1] - size * math.sqrt(2) / 2, -0.3, 0.3, into, 135, away[1])
    d.write("long-side", "into" if into else "out")


# A sector of 360/n, its copies all the way round, and a bore through all their joints.
def sectors(size, places, n, inner):
    d = Doc(size, places)
    a = 2 * pi / n
    points = [(d.at(size), 0.0), (d.at(size * math.cos(a)), d.at(size * math.sin(a)))]
    points = [(d.at(inner * size), 0.0)] + points
    if inner:
        points.append((d.at(inner * size * math.cos(a)), d.at(inner * size * math.sin(a))))
    high = part(d, 1, 3)
    d.sketch("s0000001", "xy", points)
    d.pad("p0000001", "s0000001", high[0])
    d.add("n0000001", "polar_pattern", base="p0000001", copies=dict(type="solid"), axis="z", reversed=False,
          distribution=dict(type="extent", angle=360), count=n, skip=[])
    off = max(abs(math.hypot(*q) * math.sin(math.atan2(q[1], q[0]) - a)) for q in points[2:])
    # Next to one another, two share a sliver where they're a little wide.
    lap = shared(points, turned(points, a)) or [(0, 0)]
    ring = n * (area_of(points) - area_of(lap)) * high[1]
    faces = n * (1 - inner) * size * high[1]
    d.makes("n0000001", "f", ring, faces, off)
    bore = part(d, 9, 20) if inner else part(d, 7, 20)
    d.add("d0000001", "cylinder", position=[0, 0, -1], radius=bore[0], height=part(d, 1, 3)[1] + 2)
    d.add("k0000001", "cut", base="n0000001", tool="d0000001")
    d.makes("k0000001", "k", ring - n * (in_disc(points, bore[1]) - in_disc(lap, bore[1])) * high[1], faces, off)
    d.write("sectors", "%d%s" % (n, "-ring" if inner else ""))


# A turned part, a boss of its own radius on its end, and a bore through both.
def shaft(size, places):
    d = Doc(size, places)
    r1, high = d.at(size / 3), d.at(size / 2)
    r2 = size / 3 if places == "6" else round(size / 3, 6) if places == "full" else round(size / 6, int(places)) * 2
    d.sketch("s0000001", "xz", [(0.0, 0.0), (r1, 0.0), (r1, high), (0.0, high)])
    d.add("r0000001", "revolve", sketch="s0000001", axis="y_axis", extent=dict(type="one_side", angle=360, reversed=False))
    d.sketch("s0000002", dict(face="r0000001.revolve.Face(G s0000001.sketch.Edge.na000003)", x="+x", reversed=False), circle=(0.0, 0.0, r2))
    more = part(d, 2, 7)
    d.pad("p0000001", "s0000002", more[0], base="r0000001")
    whole = pi * (r1 * r1 * high + r2 * r2 * more[1])
    near = 2 * pi * r1 * size
    d.makes("p0000001", "f", whole, near, r2 - r1)
    bore = part(d, 1, 7)
    d.add("d0000001", "cylinder", position=[0, 0, -1], radius=bore[0], height=size + 2)
    d.add("k0000001", "cut", base="p0000001", tool="d0000001")
    d.makes("k0000001", "k", whole - pi * bore[1] ** 2 * (high + more[1]), near, r2 - r1)
    d.write("shaft", "boss")


# A turned part and a rod of the same nominal radius that share a length of it.
def sleeve(size, places):
    d = Doc(size, places)
    r1, high = d.at(size / 3), d.at(size / 2)
    r2 = d.long("L / 3", 1 / 3)
    if places not in ("full", "6"):
        v = round(size / 6, int(places)) * 2
        r2 = (v, v)
    if places == "6":
        r1 = d.at(size / 6) * 2
    low, tall = part(d, 1, 5), part(d, 1, 1)
    d.sketch("s0000001", "xz", [(0.0, 0.0), (r1, 0.0), (r1, high), (0.0, high)])
    a, b = pi * r1 * r1 * high, pi * r2[1] ** 2 * tall[1]
    both = pi * min(r1, r2[1]) ** 2 * (high - low[1])
    for n, (op, word) in enumerate(OPS):
        one, two = "r000000%d" % (n + 1), "d000000%d" % (n + 1)
        d.add(one, "revolve", sketch="s0000001", axis="y_axis", extent=dict(type="one_side", angle=360, reversed=False))
        d.add(two, "cylinder", position=[0, 0, low[0]], radius=r2[0], height=tall[0])
        id = d.add(op + "0000001", word, base=one, tool=two)
        d.makes(id, op, {"f": a + b - both, "k": a - both, "c": both}[op], 2 * pi * r1 * size, r2[1] - r1)
    d.write("sleeve", "rod")


# The area of a circle of radius r2 that's outside one of radius r1, `apart` between their
# centres: from the first's centre, a sum over directions, each difference taken as one.
def outside(r1, r2, apart):
    total, n = 0.0, 20000
    for k in range(n):
        c, s = math.cos(2 * pi * (k + 0.5) / n), math.sin(2 * pi * (k + 0.5) / n)
        root = math.sqrt(r2 * r2 - (apart * s) ** 2)
        over = (r2 - r1) + apart * c - (apart * s) ** 2 / (r2 + root)
        total += max(0.0, over) * (2 * r1 + over)
    return total * pi / n


# A hole of diameter L/3 and a pin of radius L/6, in a plate; or in the k-th of n holes round a
# disc, the pin put where a sum says.
def pin(size, places, op, n):
    d = Doc(size, places)
    thick, bore, radius = part(d, 1, 4), part(d, 1, 3), part(d, 1, 6)
    if n:
        bore, radius = part(d, 1, 7), part(d, 1, 14)
        d.add("d0000001", "cylinder", position=[0, 0, 0], radius=part(d, 1, 1)[0], height=thick[0])
        solid, base = pi * size * size * thick[1], "d0000001"
        x, y = 0.7 * size, 0.0
    else:
        d.box("b0000001", [0, 0, 0], [part(d, 1, 1)[0], part(d, 1, 1)[0], thick[0]])
        solid, base = size * size * thick[1], "b0000001"
        x, y = size / math.sqrt(5), size / math.sqrt(3)
    x, y = d.at(x), d.at(y)
    d.sketch("s0000001", "xy", [(x, y)], closed=False)
    d.add("h0000001", "hole", base=base, sketch="s0000001", diameter=bore[0], head=dict(type="none"),
          extent=dict(type="through_all", reversed=True))
    r1, r2 = bore[1] / 2, radius[1]
    solid -= pi * r1 * r1 * thick[1]
    base = "h0000001"
    wall = 2 * pi * r1 * thick[1]
    d.makes(base, "k", solid, wall, 0)
    if n:
        d.add("n0000001", "polar_pattern", base="h0000001", copies=dict(type="features", features=["h0000001"]), axis="z",
              reversed=False, distribution=dict(type="extent", angle=360), count=n, skip=[])
        solid -= (n - 1) * pi * r1 * r1 * thick[1]
        base = "n0000001"
        d.makes(base, "k", solid, wall, 0)
        a = 2 * pi * (n // 3) / n
        x, y = 0.7 * size * math.cos(a), 0.7 * size * math.sin(a)
        at = (nm(x), nm(y)) if places in ("full", "6") else (round(x, int(places)), round(y, int(places)))
    else:
        at = (nm(x), nm(y))
        if places in ("4", "3"):
            at = (round(at[0], int(places) - 1), round(at[1], int(places) - 1))
    apart = math.hypot(at[0] - x, at[1] - y)
    longer = part(d, 1, 10)
    d.add("d0000002", "cylinder", position=[at[0], at[1], 0], radius=radius[0], height=thick[0] if op == "k" else "=L / 4 + L / 10")
    tall = thick[1] if op == "k" else nm(size / 4 + size / 10)
    id = d.add(op + "0000001", dict(OPS)[op], base=base, tool="d0000002")
    # What of the pin is in the plate: all but the hole, a sliver.
    held = outside(r1, r2, apart)
    d.makes(id, op, {"f": solid + pi * r2 * r2 * tall - held * thick[1], "k": solid - held * thick[1], "c": held * thick[1]}[op],
            2 * wall, abs(r2 - r1) + apart)
    d.write("pin%d" % n if n else "pin", dict(OPS)[op])


# n boxes of L/n side by side by their spacing, on a plate L long.
def row(size, places, n, op):
    d = Doc(size, places)
    each = part(d, 1, n)
    d.box("b0000001", [0, 0, 0], [each[0], part(d, 1, 5)[0], part(d, 1, 4)[0]])
    d.add("n0000001", "linear_pattern", base="b0000001", copies=dict(type="solid"),
          directions=[dict(along="x", reversed=False, distribution=dict(type="spacing", length=each[0]), count=n)], skip=[])
    wide, tall = part(d, 1, 5)[1], part(d, 1, 4)[1]
    boxes = (0, n * each[1], 0, wide, 0, tall)
    d.makes("n0000001", "f", n * each[1] * wide * tall, n * wide * tall, 0)
    down = part(d, 3, 10)
    d.box("b0000002", [0, 0, "=0 mm - L / 7" if places in ("full", "6") else -part(d, 1, 7)[1]], [part(d, 1, 1)[0], part(d, 1, 2)[0], down[0]])
    low = -part(d, 1, 7)[1]
    plate = (0, size, 0, part(d, 1, 2)[1], low, low + down[1])
    id = d.add(op + "0000001", dict(OPS)[op], base="n0000001", tool="b0000002")
    d.makes(id, op, volume((op, boxes, plate)), size * size, n * each[1] - size)
    d.write("row%d" % n, dict(OPS)[op])


SIZES = (0.6, 1, 1.5, 2, 3.175, 5, 8, 12.7, 25.4, 40, 100, 300)
# Where a nanometre is near the fuzzy value, more of them, with nothing typed short.
SMALL = (0.4, 0.5, 0.7, 0.8, 1.2, 1.3, 1.7, 2.3, 2.9)


def used(size, places):
    return places in ("full", "6") or size not in SMALL and (places == "4" or size >= 5)




# What goes wrong of what's typed to 3 or 4 decimals, first as typed.
def ten():
    for places in ("4", "6"):
        level(40, places, "thirds")
        level(40, places, "sevenths")
        neighbour(40, places, "same", "k")
        neighbour(40, places, "smaller", "c")
        neighbour(40, places, "smaller", "f")
    for places in ("4", "6", "full"):
        mirrored(25.4, places, 37)
        mirrored(5, places, 52)
        sectors(5, places, 11, 0.3)
        sectors(3.175, places, 9, 0.3)
    for places in ("3", "6", "full"):
        sectors(40, places, 11, 0)


if sys.argv[2:] == ["ten"]:
    ten()
else:
    for i, size in enumerate(SIZES + SMALL):
        for places in ("6", "4", "3"):
            if not used(size, places):
                continue
            for what in SPLITS:
                butt(size, places, what)
                level(size, places, what)
            for n, (op, _) in enumerate(OPS):
                neighbour(size, places, ("same", "smaller")[(i + n) % 2], op)
                row(size, places, (3, 7, 9, 11, 12)[(i + n) % 5], op)
            for what in ("through", "joint", "sevenths"):
                pocket(size, places, what)
            long_side(size, places, False)
            long_side(size, places, True)
        for n, places in enumerate(("full", "6", "4", "3")):
            if not used(size, places):
                continue
            for angle in ((22.5, 37), (30, 60), (37, 15), (52, 30))[(i + n) % 4]:
                mirrored(size, places, angle)
            tilted_pad(size, places, (22.5, 30, 37, 60)[(i + n) % 4], False)
            tilted_pad(size, places, (22.5, 30, 37, 60)[(i + n) % 4], True)
            for k, around in enumerate((7, 9, 11)):
                sectors(size, places, around, 0.3 if (i + k + n) % 2 else 0)
            shaft(size, places)
            sleeve(size, places)
            for op, _ in OPS:
                pin(size, places, op, 0)
            pin(size, places, OPS[(i + n) % 3][0], (7, 9, 11)[(i + n) % 3])

json.dump(manifest, open(os.path.join(out, "manifest.json"), "w"), indent=0)
# In no order of size or family, so a run cut short has some of each.
names = sorted(manifest)
random.Random(1).shuffle(names)
open(os.path.join(out, "order.txt"), "w").write("".join(name + "\n" for name in names))
print(len(manifest), "documents,", sum(len(m["made"]) for m in manifest.values()), "booleans")
