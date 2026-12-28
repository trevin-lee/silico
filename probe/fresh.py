# Temporary: documents made fresh from a seed, by families probe/flush.py doesn't have, so a
# fuzzy value isn't judged on the parts it was picked on.
#   python3 -I fresh.py DIR fresh SEED     faces meant to be flush, off by rounding: towers ten
#       deep, long racks, sectors by a typed angle, lofts, drafts, pipes, threads that touch
#       their core, lids, hexagons, keys, sketches on slanted faces, tilted towers
#   python3 -I fresh.py DIR ordinary SEED  whole parts as people draw them, not built to sit
#       near anything: plates, brackets, flanges, boxes with lids, shafts, channels, ...
# Each writes DIR/NAME.silico, DIR/manifest.json, and DIR/order.txt, as flush.py does. Every
# volume is by hand, from the numbers as the document holds them.
import json, math, os, random, re, sys
from math import pi

here = os.path.dirname(os.path.abspath(__file__))
wanted, seed = sys.argv[2], int(sys.argv[3])
sys.argv = sys.argv[:2]
exec(open(os.path.join(here, "flush.py")).read().split("\nOPS = ")[0])

TOP = "%s.pad.Face(G %s.sketch.Face1)"
SIDE = "%s.pad.Face(G %s.sketch.Edge.na%06d)"
rng = random.Random(seed)


def on(face, x="+x"):
    return dict(face=face, x=x, reversed=False)


def box_rect(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


class New(Doc):
    # A length k/n of the size: an expression, or a number as typed.
    def of(self, k, n):
        return self.long("L * %d / %d" % (k, n), k / n)

    # An angle, in degrees: "=text", held to a nanodegree, or typed.
    def turn(self, text, value):
        if self.places in ("full", "6"):
            return "=" + text, round(value, 9)
        v = round(value, int(self.places))
        return v, v

    # A length worked out outside a sketch: an expression, or typed.
    def worked(self, text, value):
        if self.places in ("full", "6"):
            return "=" + text, nm(value)
        v = round(value, int(self.places))
        return v, v

    def hole(self, id, base, sketch, across, head=None, deep=None, reversed=False):
        extent = dict(type="blind", depth=deep, drill_point=dict(type="flat"), reversed=reversed) if deep is not None else dict(type="through_all", reversed=reversed)
        return self.add(id, "hole", base=base, sketch=sketch, diameter=across, head=head or dict(type="none"), extent=extent)

    def pocket(self, id, base, sketch, deep=None, reversed=False):
        extent = dict(type="one_side", length=deep, reversed=reversed) if deep is not None else dict(type="through_all", reversed=reversed)
        return self.add(id, "pocket", base=base, sketch=sketch, extent=extent)

    def turned(self, id, sketch, type="revolve", base=None):
        more = {"base": base} if base else {}
        return self.add(id, type, sketch=sketch, axis="y_axis", extent=dict(type="one_side", angle=360, reversed=False), **more)

    # A sketch of an open path: up z by `rise`, then a quarter turn of radius `bend` to +x, then
    # `run` along x; or the turn `angle` degrees about.
    def path(self, id, rise, bend, run, angle):
        a = math.radians(angle)
        c, s = (0.0, 1.0) if angle == 90 else (math.cos(a), math.sin(a))
        end = (bend - bend * c, rise + bend * s)
        far = (end[0] + run * s, end[1] + run * c)
        at = lambda q: tuple(round(v, 12) for v in q)
        points = [(0.0, 0.0), (0.0, rise), at((bend, rise)), at(end), at(far)]
        p = [dict(id="pa%06d" % (n + 1), x=x, y=y, construction=False) for n, (x, y) in enumerate(points)]
        lines = [dict(id="na000001", **{"from": "pa000001", "to": "pa000002"}, construction=False),
                 dict(id="na000002", **{"from": "pa000004", "to": "pa000005"}, construction=False)]
        # Clockwise as the path runs, so the arc is from its far end back.
        arcs = [dict(id="aa000001", center="pa000003", start="pa000004", end="pa000002", construction=False)]
        self.add(id, "sketch", plane="xz", points=p, lines=lines, circles=[], arcs=arcs, constraints=[])
        return far

    def ends(self, family, n, extra=None):
        name = "%s%03d-%s" % (family, n, self.places)
        assert name not in manifest, name
        with open(os.path.join(out, name + ".silico"), "w") as f:
            json.dump(dict(silico=1, units=dict(length="mm", resolution="1nm"), naming=11,
                           parameters=[dict(name="L", kind="length", value=self.size)], features=self.features), f, indent=1)
        manifest[name] = dict(family=family, what=str(n), size=self.size, places=self.places, made=self.made, **(extra or {}))


def spread(total, parts):
    # `parts` whole numbers at least 1 that make `total`.
    at = sorted(rng.sample(range(1, total), parts - 1))
    return [b - a for a, b in zip([0] + at, at + [total])]


def one_of(d, base, tool, a, b, both, area, gap, op):
    id = d.add(op + "0000001", dict(OPS_)[op], base=base, tool=tool)
    d.makes(id, op, {"f": a + b - both, "k": a - both, "c": both}[op], area, gap)


OPS_ = (("f", "fuse"), ("k", "cut"), ("c", "common"))


# Pads one on another, up to ten deep, each a share of L, beside a column L tall.
def tower(d, n, pick):
    deep, op = pick["deep"], pick["op"]
    r = [rect_of(d, 0, 0, 1, 0.6), rect_of(d, 0.1, 0.1, 0.9, 0.6)]
    shares = pick["shares"]
    total = sum(shares)
    z, solid, base = 0.0, None, None
    for k, share in enumerate(shares):
        high = d.of(share, total)
        s, p = "s00000%02d" % k, "p00000%02d" % k
        outline = r[k % 2 if pick["steps"] else 0]
        d.sketch(s, "xy" if k == 0 else on(TOP % (base, before)), outline)
        d.pad(p, s, high[0], base=base)
        block = slab(outline, z, z + high[1])
        solid = block if solid is None else ("f", solid, block)
        if k:
            d.makes(p, "f", volume(solid), area_of(outline), 0)
        z, base, before = z + high[1], p, s
    beside = rect_of(d, 0.5, 0.2, 1.4, 0.4)
    d.sketch("sb000001", "xy", beside)
    d.pad("pb000001", "sb000001", d.of(1, 1)[0])
    id = d.add(op + "0000001", dict(OPS_)[op], base=base, tool="pb000001")
    d.makes(id, op, volume((op, solid, slab(beside, 0, d.size))), d.size * d.size, z - d.size)


def rect_of(d, x0, y0, x1, y1):
    return box_rect(*(d.at(v * d.size) for v in (x0, y0, x1, y1)))


def slab(points, z0, z1):
    return (points[0][0], points[2][0], points[0][1], points[2][1], z0, z1)


# Teeth of L/n beside a bar L long, by their spacing, each on the next, and a cap on both ends.
def rack(d, n, pick):
    count = pick["count"]
    each = d.of(1, count)
    wide = d.at(d.size / count)
    bar, high = rect_of(d, 0, 0, 1, 0.2), d.of(1, 10)
    y0, y1 = bar[2][1], d.at(0.3 * d.size)
    d.sketch("s0000001", "xy", bar)
    d.pad("p0000001", "s0000001", high[0])
    d.sketch("s0000002", "xy", box_rect(0.0, y0, wide, y1))
    d.pad("p0000002", "s0000002", high[0], base="p0000001")
    solid = area_of(bar) * high[1]
    tooth = wide * (y1 - y0) * high[1]
    d.makes("p0000002", "f", solid + tooth, tooth, 0)
    d.add("t0000001", "linear_pattern", base="p0000002", copies=dict(type="features", features=["p0000002"]),
          directions=[dict(along="x", reversed=False, distribution=dict(type="spacing", length=each[0]), count=count)], skip=[])
    lap = max(0.0, wide - each[1])
    solid += count * tooth - (count - 1) * lap * (y1 - y0) * high[1]
    end = (count - 1) * each[1] + wide
    d.makes("t0000001", "f", solid, count * (y1 - y0) * high[1], wide - each[1])
    cap = box_rect(bar[1][0], 0.0, d.at(1.1 * d.size), y1)
    d.sketch("s0000003", "xy", cap)
    d.pad("p0000003", "s0000003", high[0], base="t0000001")
    solid += (area_of(cap) - max(0.0, end - bar[1][0]) * (y1 - y0)) * high[1]
    d.makes("p0000003", "f", solid, d.size * high[1], end - bar[1][0])


# A sector of 360/n, its copies by a typed angle, and a bore through their joints.
def spokes(d, n, pick):
    count, inner = pick["count"], pick["inner"]
    a = 2 * pi / count
    size = d.size
    points = [(d.at(size), 0.0), (d.at(size * math.cos(a)), d.at(size * math.sin(a)))]
    points = [(d.at(inner * size), 0.0)] + points
    if inner:
        points.append((d.at(inner * size * math.cos(a)), d.at(inner * size * math.sin(a))))
    high = d.of(1, 4)
    step = d.turn("360 deg / %d" % count, 360 / count)
    b = math.radians(step[1])
    d.sketch("s0000001", "xy", points)
    d.pad("p0000001", "s0000001", high[0])
    d.add("n0000001", "polar_pattern", base="p0000001", copies=dict(type="solid"), axis="z", reversed=False,
          distribution=dict(type="spacing", angle=step[0]), count=count, skip=[])
    laps = [(shared(points, turned(points, b)), count - 1), (shared(turned(points, (count - 1) * b), points), 1)]
    laps = [(lap or [(0, 0)], k) for lap, k in laps]
    ring = count * area_of(points) - sum(k * area_of(lap) for lap, k in laps)
    faces = count * (1 - inner) * size * high[1]
    off = max(abs(math.hypot(*q) * math.sin(math.atan2(q[1], q[0]) - t)) for q in points[2:] for t in (b, 2 * pi - (count - 1) * b))
    d.makes("n0000001", "f", ring * high[1], faces, off)
    bore = d.of(2, 5)
    d.add("d0000001", "cylinder", position=[0, 0, -1], radius=bore[0], height=nm(high[1] + 2))
    d.add("k0000001", "cut", base="n0000001", tool="d0000001")
    gone = count * in_disc(points, bore[1]) - sum(k * in_disc(lap, bore[1]) for lap, k in laps)
    d.makes("k0000001", "k", (ring - gone) * high[1], faces, off)


# A loft between two squares, and the same shape padded and drafted, taller: four slanted sides
# meant to be one.
def frustum(d, n, pick):
    a, b, high, tall = d.at(d.size), d.at(d.size * pick["top"]), d.of(3, 5), d.of(4, 5)
    w = lambda s: box_rect(-s / 2, -s / 2, s / 2, s / 2)
    d.add("w0000001", "plane", method={"type": "offset", "from": "xy", "distance": high[0]}, reversed=False)
    d.sketch("s0000001", "xy", w(a))
    d.sketch("s0000002", dict(feature="w0000001", x="+x", reversed=False), w(b))
    d.add("m0000001", "loft", sections=["s0000001", "s0000002"], ruled=True, closed=False)
    d.sketch("s0000003", "xy", w(a))
    d.pad("p0000001", "s0000003", tall[0])
    lean = math.degrees(math.atan((a - b) / 2 / high[1]))
    lean = d.turn("atan((L - L * %d / 10) / 2 / (L * 3 / 5))" % round(pick["top"] * 10), lean) if d.places != "full" else (round(lean, 9),) * 2
    d.add("t0000001", "draft", base="p0000001", faces=[SIDE % ("p0000001", "s0000003", k) for k in (1, 2, 3, 4)],
          angle=lean[0], neutral="xy", reversed=False)
    t = 2 * math.tan(math.radians(lean[1]))
    under = lambda s, z: s * s * z - s * t * z * z + t * t * z ** 3 / 3
    loft = high[1] * (a * a + a * b + b * b) / 3
    draft = under(a, tall[1])
    both = min(loft, under(a, high[1]))
    gap = abs((a - b) - t * high[1]) / 2
    base, tool = ("m0000001", "t0000001") if pick["op"] == "f" else ("t0000001", "m0000001")
    one_of(d, base, tool, *((loft, draft) if pick["op"] == "f" else (draft, loft)), both, 4 * a * high[1], gap, pick["op"])


# A ring with a conical hole, turned, and a loft that fills it; then a slot across them both.
def cone_plug(d, n, pick):
    b, a, R = d.at(d.size * pick["low"]), d.at(d.size * pick["top"]), d.at(0.7 * d.size)
    high = d.of(1, 2)
    d.sketch("s0000001", "xz", [(b, 0.0), (R, 0.0), (R, d.at(d.size / 2)), (a, d.at(d.size / 2))])
    d.turned("r0000001", "s0000001")
    d.add("w0000001", "plane", method={"type": "offset", "from": "xy", "distance": high[0]}, reversed=False)
    d.sketch("s0000002", "xy", circle=(0.0, 0.0, nm(b) if d.places == "full" else b))
    d.sketch("s0000003", dict(feature="w0000001", x="+x", reversed=False), circle=(0.0, 0.0, nm(a) if d.places == "full" else a))
    d.add("m0000001", "loft", base="r0000001", sections=["s0000002", "s0000003"], ruled=True, closed=False)
    wall = 2 * pi * max(a, b) * d.size
    whole = pi * R * R * d.at(d.size / 2)
    gap = max(abs(nm(b) - b), abs(nm(a) - a), abs(high[1] - d.at(d.size / 2)))
    d.makes("m0000001", "f", whole, wall, gap)
    w, z = d.at(0.2 * d.size), d.of(1, 4)
    x0 = nm(-w / 2)
    slot = box_rect(x0, -2 * d.size, x0 + nm(w), 2 * d.size)
    d.add("b0000001", "box", position=[x0, -nm(2 * d.size), z[0]], length=nm(w), width=nm(4 * d.size), height=nm(d.size))
    d.add("k0000001", "cut", base="m0000001", tool="b0000001")
    d.makes("k0000001", "k", whole - in_disc(slot, R) * (d.at(d.size / 2) - z[1]), wall, gap)


# A pipe bent by `angle`, and a straight one padded on from its end; then a bore along both.
def elbow(d, n, pick):
    angle = pick["angle"]
    r = d.of(1, 10)
    rise, bend, run = d.at(0.5 * d.size), d.at(0.3 * d.size), d.at(d.size / 3)
    d.sketch("s0000001", "xy", circle=(0.0, 0.0, d.at(0.1 * d.size)))
    far = d.path("s0000002", rise, bend, run, angle)
    d.add("e0000001", "sweep", sketch="s0000001", path="s0000002", orientation="follow")
    a = math.radians(angle)
    d.add("w0000001", "plane", method={"type": "angle", "from": "xy", "hinge": "y", "angle": angle}, reversed=False)
    away = nm(far[0] * math.sin(a) + far[1] * math.cos(a))
    d.add("w0000002", "plane", method={"type": "offset", "from": "w0000001", "distance": away}, reversed=False)
    up = -far[0] * math.cos(a) + far[1] * math.sin(a)
    d.sketch("s0000003", dict(feature="w0000002", x="+y", reversed=False), circle=(0.0, up, r[1]))
    more = d.of(2, 7)
    d.pad("p0000001", "s0000003", more[0], base="e0000001")
    R = d.at(0.1 * d.size)
    long = rise + bend * a + run
    true = far[0] * math.sin(a) + far[1] * math.cos(a)
    lap = max(0.0, true - away)
    solid = pi * R * R * long + pi * r[1] ** 2 * (more[1] - lap)
    d.makes("p0000001", "f", solid, 2 * pi * R * long, max(abs(true - away), abs(R - r[1])))


# A thread on a core it only touches, or sinks a hair or a tenth into; or cut from a bar whose
# wall its open side touches.
def thread(d, n, pick):
    r, tall = d.of(1, 5), d.size
    pitch = d.of(1, 8)
    w, h = d.at(0.1 * d.size), d.at(0.06 * d.size)
    z0 = d.at(0.12 * d.size)
    turns = pick["turns"]
    R = d.at(0.2 * d.size)
    if pick["how"] == "cut":
        points = [(R, z0), (R, z0 + w), (R - h, z0 + w / 2)]
        area, mid = 0.5 * w * h, R - h / 3
    else:
        foot = {"touch": R, "sunk": d.at(0.18 * d.size)}[pick["how"]]
        points = [(foot, z0), (R + h, z0 + w / 2), (foot, z0 + w)]
        share = h / (R + h - foot)
        area, mid = 0.5 * w * share * h, R + h / 3
    d.add("d0000001", "cylinder", position=[0, 0, 0], radius=r[0], height=d.of(1, 1)[0])
    d.sketch("s0000001", "xz", points)
    extent = dict(type="pitch_turns", pitch=pitch[0], turns=turns, reversed=False)
    core = pi * r[1] ** 2 * tall
    swept = area * 2 * pi * mid * turns
    wall = 2 * pi * R * turns * w
    if pick["how"] == "cut":
        d.add("y0000001", "helix_cut", base="d0000001", sketch="s0000001", axis="y_axis", extent=extent, hand=pick["hand"])
        d.makes("y0000001", "k", core - swept, wall, R - r[1])
    else:
        d.add("x0000001", "helix", base="d0000001", sketch="s0000001", axis="y_axis", extent=extent, hand=pick["hand"])
        d.makes("x0000001", "f", core + swept, wall, 0 if pick["how"] == "sunk" else R - r[1])
    # OCCT's helix walls lie within about 50 nm of the true ones.
    d.made[-1]["room"] = 5e-6 * core + wall * (5e-5 + abs(R - r[1]))


# A box hollowed from its top, and a plug drawn to its inside: four walls, and the floor or not.
def lid(d, n, pick):
    a, b, c = d.at(d.size), d.at(0.6 * d.size), d.of(2, 5)
    t = d.of(1, pick["wall"])
    d.sketch("s0000001", "xy", box_rect(0.0, 0.0, a, b))
    d.pad("p0000001", "s0000001", c[0])
    d.add("h0000001", "shell", base="p0000001", faces=[TOP % ("p0000001", "s0000001")], thickness=t[0], direction="inside", join="arc")
    s = d.at(d.size / pick["wall"])
    from_floor = pick["floor"]
    low = t if from_floor else d.of(1, 5)
    high = d.of(2 * pick["wall"] - 5, 5 * pick["wall"]) if from_floor else d.of(1, 5)
    d.add("w0000001", "plane", method={"type": "offset", "from": "xy", "distance": low[0]}, reversed=False)
    inner = box_rect(s, s, d.at(d.size - d.size / pick["wall"]), d.at(0.6 * d.size - d.size / pick["wall"]))
    d.sketch("s0000002", dict(feature="w0000001", x="+x", reversed=False), inner)
    d.pad("p0000002", "s0000002", high[0])
    outer = (0.0, a, 0.0, b, 0.0, c[1])
    hollow = (t[1], a - t[1], t[1], b - t[1], t[1], 2 * c[1])
    box = ("k", outer, hollow)
    plug = slab(inner, low[1], low[1] + high[1])
    gap = max(abs(s - t[1]), abs(inner[2][0] - (a - t[1])), abs(inner[2][1] - (b - t[1])), abs(low[1] + high[1] - c[1]))
    d.add("f0000001", "fuse", base="h0000001", tool="p0000002")
    d.makes("f0000001", "f", volume(("f", box, plug)), 4 * d.size * d.size, gap)
    bore = d.of(1, 20)
    d.add("d0000001", "cylinder", position=[d.of(1, 2)[0], d.worked("L * 3 / 10", 0.3 * d.size)[0], nm(-0.1 * d.size)], radius=bore[0], height=nm(2 * d.size))
    d.add("k0000001", "cut", base="f0000001", tool="d0000001")
    filled = min(low[1], t[1]) + high[1] if from_floor else t[1] + high[1]
    if from_floor:
        filled = low[1] + high[1]
    d.makes("k0000001", "k", volume(("f", box, plug)) - pi * bore[1] ** 2 * filled, 4 * d.size * d.size, gap)


# A hexagon by its corners, and a bar as wide as its flats, or a jaw put against one.
def hexagon(d, n, pick):
    s = d.size
    # A flat up and a flat down.
    points = [(d.at(s * math.cos(math.radians(60 * k))), d.at(s * math.sin(math.radians(60 * k)))) for k in range(6)]
    high, tall = d.of(1, 2), d.of(3, 4)
    flat = d.worked("L * sqrt(3) / 2", s * math.sqrt(3) / 2)
    d.sketch("s0000001", "xy", points)
    d.pad("p0000001", "s0000001", high[0])
    solid = area_of(points) * high[1]
    low = d.of(1, 5)
    op = pick["op"]
    if op == "j":
        y0, wide = flat[1], nm(0.5 * s) if d.places in ("full", "6") else round(0.5 * s, int(d.places))
        d.box("b0000001", [d.worked("0 mm - L / 5", -0.2 * s)[0], flat[0], low[0]], [d.of(3, 5)[0], wide, tall[0]])
        x0 = d.worked("0 mm - L / 5", -0.2 * s)[1]
        bar = box_rect(x0, y0, x0 + d.of(3, 5)[1], y0 + wide)
        op = "f"
    else:
        down = d.worked("0 mm - L * sqrt(3) / 2", -s * math.sqrt(3) / 2)
        wide = d.worked("L * sqrt(3)", s * math.sqrt(3))
        x0 = d.worked("0 mm - L * 2", -2 * s)
        d.box("b0000001", [x0[0], down[0], low[0]], [d.of(2, 1)[0], wide[0], tall[0]])
        bar = box_rect(x0[1], down[1], x0[1] + d.of(2, 1)[1], down[1] + wide[1])
    both = area_of(shared(points, bar) or [(0, 0)]) * (high[1] - low[1])
    gap = max(abs(abs(p[1]) - abs(q)) for p in points if abs(p[1]) > 0.5 * s for q in ((flat[1],) if pick["op"] == "j" else (bar[0][1], bar[2][1])))
    one_of(d, "p0000001", "b0000001", solid, area_of(bar) * tall[1], both, 6 * s * s, gap, op)


# A shaft with a slot drawn to its key's width, and the key put in it by its size.
def key(d, n, pick):
    R, long = d.of(1, 2), d.of(3, 2)
    w = pick["wide"]
    half = d.at(d.size * w / 2)
    y0 = d.at(0.35 * d.size)
    d.add("d0000001", "cylinder", position=[0, 0, 0], radius=R[0], height=long[0])
    slot = box_rect(-half, y0, half, d.at(d.size))
    d.sketch("s0000001", "xy", slot)
    deep = d.of(2, 3)
    d.pocket("q0000001", "d0000001", "s0000001", deep[0], reversed=True)
    solid = pi * R[1] ** 2 * long[1] - in_disc(slot, R[1]) * deep[1]
    walls = 4 * d.size * d.size
    d.makes("q0000001", "k", solid, walls, 0)
    k = round(w * 100)
    x0, wide, up = d.worked("0 mm - L * %d / 200" % k, -d.size * w / 2), d.of(k, 100), d.of(1, 4)
    y = d.worked("L * 7 / 20", 0.35 * d.size)
    d.box("b0000001", [x0[0], y[0], 0], [wide[0], up[0], deep[0]])
    bar = box_rect(x0[1], y[1], x0[1] + wide[1], y[1] + up[1])
    held = in_disc(bar, R[1]) - in_disc(shared(bar, slot) or [(0, 0)], R[1])
    gap = max(abs(x0[1] + half), abs(x0[1] + wide[1] - half), abs(y[1] - y0))
    d.add("f0000001", "fuse", base="q0000001", tool="b0000001")
    d.makes("f0000001", "f", solid + (area_of(bar) - held) * deep[1], walls, gap)


# A prism with a slanted side, a boss sketched on that side as tall as the prism, and a hole
# through the two as deep as the boss.
def slanted(d, n, pick):
    a = math.radians(pick["angle"])
    s = d.size
    points = [(0.0, 0.0), (d.at(s), 0.0), (d.at(s - 0.8 * s * math.cos(a)), d.at(0.8 * s * math.sin(a))), (0.0, d.at(0.8 * s * math.sin(a)))]
    high = d.of(1, 3)
    d.sketch("s0000001", "xy", points)
    d.pad("p0000001", "s0000001", high[0])
    (x0, y0), (x1, y1) = points[1:3]
    long = math.hypot(x1 - x0, y1 - y0)
    along = ((x1 - x0) / long, (y1 - y0) / long)
    normal = (along[1], -along[0])
    # The face's sketch: x up z, y = normal x z = (ny, -nx) = back along the side.
    at = lambda t: -(x0 + t * along[0]) * along[0] - (y0 + t * along[1]) * along[1]
    h, t0, t1 = d.at(s / 3), 0.2 * long, 0.7 * long
    v0, v1 = d.at(at(t1)), d.at(at(t0))
    d.sketch("s0000002", on(SIDE % ("p0000001", "s0000001", 2), "+z"), box_rect(0.0, v0, h, v1))
    out_ = d.of(1, 6)
    d.pad("p0000002", "s0000002", out_[0], base="p0000001")
    solid = area_of(points) * high[1]
    boss = h * (v1 - v0) * out_[1]
    faces = 2 * s * s
    d.makes("p0000002", "f", solid + boss, faces, h - high[1])
    mid = (d.at(s / 6), d.at((at(t0) + at(t1)) / 2))
    d.sketch("s0000003", on(TOP % ("p0000002", "s0000002"), "+z"), [mid], closed=False)
    across = d.of(1, 9)
    d.hole("h0000001", "p0000002", "s0000003", across[0], deep=out_[0])
    d.makes("h0000001", "k", solid + boss - pi * across[1] ** 2 / 4 * out_[1], faces, h - high[1])


# A boss of two pads on a plate, and a hole as deep as both: its floor the plate's top.
def counterbore(d, n, pick):
    u, v, total = pick["split"]
    s = d.size
    plate, thick = rect_of(d, -0.5, -0.5, 0.5, 0.5), d.of(1, 6)
    r = d.of(1, 4)[1]
    one, two, both = d.of(u, total), d.of(v, total), d.of(u + v, total)
    d.sketch("s0000001", "xy", plate)
    d.pad("p0000001", "s0000001", thick[0])
    solid = area_of(plate) * thick[1]
    base = ("p0000001", "s0000001")
    for k, high in ((2, one), (3, two)):
        d.sketch("s000000%d" % k, on(TOP % base), circle=(0.0, 0.0, r))
        d.pad("p000000%d" % k, "s000000%d" % k, high[0], base=base[0])
        base = ("p000000%d" % k, "s000000%d" % k)
        solid += pi * r * r * high[1]
        d.makes(base[0], "f", solid, 4 * r * r + 7 * r * high[1], 0)
    d.sketch("s0000004", on(TOP % base), [(0.0, 0.0)], closed=False)
    across = d.of(1, 4)
    head = dict(type="counterbore", diameter=d.of(1, 3)[0], depth=both[0]) if pick["head"] else None
    d.hole("h0000001", base[0], "s0000004", across[0], head=head, deep=None if head else both[0])
    gap = one[1] + two[1] - both[1]
    if head:
        solid -= pi * (d.of(1, 3)[1] / 2) ** 2 * both[1] + pi * (across[1] / 2) ** 2 * (thick[1] + gap)
    else:
        solid -= pi * (across[1] / 2) ** 2 * both[1]
    d.makes("h0000001", "k", solid, s * s, gap)


# Half a part from a plane a share of L off the origin's, mirrored in it.
def half_off(d, n, pick):
    k, m = pick["share"]
    x0 = d.at(d.size * k / m)
    away = d.of(k, m)
    points = [(x0, 0.0), (d.at(d.size * k / m + 0.6 * d.size), 0.0), (d.at(d.size * k / m + 0.4 * d.size), d.at(0.5 * d.size)), (x0, d.at(0.7 * d.size))]
    high = d.of(1, 5)
    d.add("w0000001", "plane", method={"type": "offset", "from": "yz", "distance": away[0]}, reversed=False)
    d.sketch("s0000001", "xy", points)
    d.pad("p0000001", "s0000001", high[0])
    d.add("m0000001", "mirror", base="p0000001", copies=dict(type="solid"), plane="w0000001")
    lap = max(0.0, 2 * (away[1] - x0))
    solid = (2 * area_of(points) - lap * 0.7 * d.size) * high[1]
    d.makes("m0000001", "f", solid, d.size * d.size, 2 * (away[1] - x0))
    d.add("d0000001", "cylinder", position=[away[0], d.of(3, 10)[0], -1], radius=d.of(1, 10)[0], height=nm(high[1] + 2))
    d.add("k0000001", "cut", base="m0000001", tool="d0000001")
    d.makes("k0000001", "k", solid - pi * d.of(1, 10)[1] ** 2 * high[1], d.size * d.size, 2 * (away[1] - x0))


# Pads one on another off a tilted plane, beside a column as tall, drawn on the plane too.
def leaning(d, n, pick):
    d.add("w0000001", "plane", method={"type": "angle", "from": "xy", "hinge": "x", "angle": pick["angle"]}, reversed=False)
    ground = dict(feature="w0000001", x="+x", reversed=False)
    shares, op = pick["shares"], pick["op"]
    r = rect_of(d, 0, 0, 1, 0.6)
    z, solid, base = 0.0, None, None
    for k, share in enumerate(shares):
        high = d.of(share, sum(shares))
        s, p = "s00000%02d" % k, "p00000%02d" % k
        d.sketch(s, ground if k == 0 else on(TOP % (base, before)), r)
        d.pad(p, s, high[0], base=base)
        z += high[1]
        if k:
            d.makes(p, "f", area_of(r) * z, area_of(r), 0)
        base, before = p, s
    beside = rect_of(d, 0.5, 0.2, 1.4, 0.4)
    d.sketch("sb000001", ground, beside)
    d.pad("pb000001", "sb000001", d.of(1, 1)[0])
    id = d.add(op + "0000001", dict(OPS_)[op], base=base, tool="pb000001")
    d.makes(id, op, volume((op, slab(r, 0, z), slab(beside, 0, d.size))), d.size * d.size, z - d.size)


def shares_():
    deep = rng.randint(2, 10)
    return spread(rng.randint(deep + 1, 3 * deep + 5), deep)


FRESH = {
    "tower": (tower, lambda: dict(deep=0, shares=shares_(), steps=rng.random() < 0.5, op=rng.choice("fkc"))),
    "rack": (rack, lambda: dict(count=rng.choice((7, 11, 15, 20, 30, 50, 70, 100)))),
    "spokes": (spokes, lambda: dict(count=rng.choice((5, 7, 8, 9, 11, 13)), inner=rng.choice((0, 0.3)))),
    "frustum": (frustum, lambda: dict(top=rng.choice((0.4, 0.5, 0.6, 0.7, 0.8)), op=rng.choice("fkc"))),
    "cone-plug": (cone_plug, lambda: dict(low=rng.choice((0.1, 0.2, 0.3, 0.37)), top=rng.choice((0.35, 0.4, 0.45, 0.5)))),
    "elbow": (elbow, lambda: dict(angle=90)),
    "thread": (thread, lambda: dict(turns=rng.choice((2, 3, 3.5, 4.25, 5)), hand=rng.choice(("left", "right")), how=rng.choice(("touch", "touch", "cut", "cut", "sunk")))),
    "lid": (lid, lambda: dict(wall=rng.choice((13, 17, 20, 23, 30, 37)), floor=rng.random() < 0.5)),
    "hexagon": (hexagon, lambda: dict(op=rng.choice("fkcj"))),
    "key": (key, lambda: dict(wide=rng.choice((0.11, 0.14, 0.17, 0.2, 0.23)))),
    "slanted": (slanted, lambda: dict(angle=rng.choice((25, 35, 40, 50, 55, 65)))),
    "counterbore": (counterbore, lambda: dict(split=rng.choice(((1, 2, 7), (2, 3, 11), (1, 1, 6), (3, 4, 13), (2, 5, 9), (1, 3, 14))), head=rng.random() < 0.5)),
    "half-off": (half_off, lambda: dict(share=rng.choice(((1, 3), (1, 7), (2, 9), (3, 11), (5, 6))))),
    "leaning": (leaning, lambda: dict(angle=rng.choice((12.5, 20, 30, 37, 45, 52)), shares=shares_(), op=rng.choice("fkc"))),
}


def fresh(each):
    for family, (make, pick) in FRESH.items():
        for n in range(each):
            size = float("%.3g" % 10 ** rng.uniform(math.log10(2), 3))
            chosen = pick()
            for places in ("3", "4", "6", "full"):
                if places == "3" and size < 5 or family == "thread" and (n % 3 or places == "3"):
                    continue
                if family == "elbow" and places == "full":
                    chosen = dict(chosen, angle=rng.choice((30, 45, 60, 75)))
                d = New(size, places)
                make(d, n, chosen)
                d.ends(family, n, dict(pick={k: v for k, v in chosen.items()}))


# Whole parts, as a person draws them. A length is typed: whole or half millimetres, to a
# tenth, to a hundredth, in sixteenths of an inch (typed in millimetres to 4 decimals), or as a
# share of the part's length. Places worked out in a sketch (a hexagon's corners, a slanted
# rib's) are the solver's, in full, or typed to 3 decimals.
class Part(New):
    def __init__(self, style, size):
        super().__init__(size, "6")
        self.style = style

    # A length of about x: (what the field holds, its value).
    def near(self, x):
        style = self.style
        if style == "share":
            n = rng.choice((2, 3, 4, 5, 6, 8, 10, 12, 16))
            k = max(1, round(x / self.size * n))
            while k / n > 1.3 * x / self.size and n < 200:
                n *= 2
                k = max(1, round(x / self.size * n))
            g = math.gcd(k, n)
            return self.long("L * %d / %d" % (k // g, n // g), k / n)
        v = {"whole": lambda: max(0.5, round(2 * x) / 2), "tenth": lambda: max(0.1, round(x, 1)),
             "hundredth": lambda: max(0.05, round(x, 2)), "inch": lambda: round(max(1, round(x / 1.5875)) * 1.5875, 4)}[style]()
        return v, v

    # A sketch's number: what its dimensions add up to.
    def sum(self, *x):
        return round(sum(x), 6) + 0.0

    # One the solver works out, in full or typed to 3 decimals.
    def found(self, x):
        return x if self.style == "share" or self.exact else round(x, 3)

    def boolean(self, id, op, solid, area=0.0, gap=0.0):
        # Within a part in a million, and what a gap of its own could make.
        self.makes(id, op, solid, area, gap)
        self.made[-1]["room"] = 3e-6 * max(solid, 1e-9) + area * gap


def by_centre(w, h, x=0.0, y=0.0):
    return box_rect(x - w / 2, y - h / 2, x + w / 2, y + h / 2)


def plate(d):
    (wf, w), (hf, h), (tf, t) = d.near(d.size), d.near(d.size * rng.uniform(0.4, 0.9)), d.near(d.size * rng.uniform(0.05, 0.15))
    least = min(w, h)
    d.sketch("s0000001", "xy", box_rect(0.0, 0.0, w, h))
    d.pad("p0000001", "s0000001", tf)
    solid, base = w * h * t, "p0000001"
    if rng.random() < 0.4:
        (rf, r) = d.near(least * 0.06)
        base = d.add("r0000001", "fillet", base=base, edges=["p0000001.pad.Edge(G s0000001.sketch.Vertex.pa%06d)" % k for k in (1, 2, 3, 4)], radius=rf)
        solid -= (4 - pi) * r * r * t
    top = on(TOP % ("p0000001", "s0000001"))
    # Four holes in the corners, drawn or patterned.
    e, dia = d.near(least * 0.14)[1], d.near(least * 0.08)
    counter = rng.random() < 0.4 and t > 3 * dia[1] * 0.4
    head = dict(type="counterbore", diameter=d.near(dia[1] * 1.7)[0], depth=d.near(t * 0.4)[0]) if counter else None
    each = pi * dia[1] ** 2 / 4 * t
    if head:
        big, deep = d.value(head["diameter"]), d.value(head["depth"])
        each += pi * (big ** 2 - dia[1] ** 2) / 4 * deep
    if rng.random() < 0.5:
        d.sketch("s0000002", top, [(e, e), (d.sum(w, -e), e), (d.sum(w, -e), d.sum(h, -e)), (e, d.sum(h, -e))], closed=False)
        base = d.hole("h0000001", base, "s0000002", dia[0], head)
        solid -= 4 * each
        d.boolean(base, "k", solid)
    else:
        d.sketch("s0000002", top, [(e, e)], closed=False)
        base = d.hole("h0000001", base, "s0000002", dia[0], head)
        solid -= each
        d.boolean(base, "k", solid)
        base = d.add("t0000001", "linear_pattern", base=base, copies=dict(type="features", features=["h0000001"]), skip=[],
                     directions=[dict(along=a, reversed=False, distribution=dict(type="spacing", length=d.sum(v, -2 * e)), count=2) for a, v in (("x", w), ("y", h))])
        solid -= 3 * each
        d.boolean(base, "k", solid)
    # A boss in the middle, and a bore through it and the plate.
    (rf, r), (upf, up) = d.near(least * 0.16), d.near(t * rng.uniform(0.5, 2))
    d.sketch("s0000003", top, circle=(d.sum(w / 2), d.sum(h / 2), r))
    base = d.pad("p0000002", "s0000003", upf, base=base)
    solid += pi * r * r * up
    d.boolean(base, "f", solid)
    bore = d.near(r)
    if bore[1] < 1.9 * r:
        d.sketch("s0000004", on(TOP % ("p0000002", "s0000003")), [(d.sum(w / 2), d.sum(h / 2))], closed=False)
        base = d.hole("h0000002", base, "s0000004", bore[0], deep=upf if rng.random() < 0.3 else None)
        deep = up if "depth" in d.features[-1]["extent"] else up + t
        solid -= pi * bore[1] ** 2 / 4 * deep
        d.boolean(base, "k", solid)
    # A slot to one side.
    (sf, s), long = d.near(w * 0.08), d.near(h * 0.4)[1]
    if s < 0.2 * w and long < 0.6 * h:
        cut = d.near(t * 0.5)
        through = rng.random() < 0.5 or cut[1] >= t
        d.sketch("s0000005", top, by_centre(s, long, d.sum(w * 0.18), d.sum(h / 2)))
        base = d.pocket("q0000001", base, "s0000005", None if through else cut[0])
        a, b = (d.features[-2]["points"][k] for k in (0, 2))
        solid -= (b["x"] - a["x"]) * (b["y"] - a["y"]) * (t if through else cut[1])
        d.boolean(base, "k", solid)


def bracket(d):
    a, b, w = (d.near(d.size * v)[1] for v in (1, rng.uniform(0.6, 1), rng.uniform(0.4, 0.9)))
    t, wide = d.near(d.size * 0.1)[1], d.near(w)
    w = wide[1]
    outline = [(0.0, 0.0), (a, 0.0), (a, t), (t, t), (t, b), (0.0, b)]
    d.sketch("s0000001", "xz", outline)
    d.pad("p0000001", "s0000001", wide[0])
    solid, base = area_of(outline) * w, "p0000001"
    floor, wall = on(SIDE % ("p0000001", "s0000001", 3)), on(SIDE % ("p0000001", "s0000001", 4), "+y")
    # A rib, in the middle or level with one side.
    leg, thick = d.near(min(a, b) * 0.45)[1], d.near(w * 0.12)
    where = rng.choice(("middle", "side", "plane"))
    corner = [(t, t), (d.sum(t, leg), t), (t, d.sum(t, leg))]
    if where == "side":
        d.sketch("s0000002", "xz", corner)
    else:
        d.add("w0000001", "plane", method={"type": "offset", "from": "xz", "distance": nm((w - thick[1]) / 2)}, reversed=False)
        d.sketch("s0000002", dict(feature="w0000001", x="+x", reversed=False), corner)
    base = d.pad("p0000002", "s0000002", thick[0], base=base)
    solid += leg * leg / 2 * thick[1]
    d.boolean(base, "f", solid)
    dia = d.near(w * 0.12)
    x = d.sum((t + leg + a) / 2) if a - t - leg > 1.5 * dia[1] else None
    for n, (place, at, room) in enumerate(((floor, x, a), (wall, d.sum((t + leg + b) / 2) if b - t - leg > 1.5 * dia[1] else None, b))):
        if at is None:
            continue
        y0, y1 = d.sum(-w / 4), d.sum(-3 * w / 4)
        d.sketch("s000000%d" % (3 + n), place, [(at, y0), (at, y1)] if n == 0 else [(y0, at), (y1, at)], closed=False)
        base = d.hole("h000000%d" % (1 + n), base, "s000000%d" % (3 + n), dia[0])
        solid -= 2 * pi * dia[1] ** 2 / 4 * t
        d.boolean(base, "k", solid)


def flange(d):
    R, t, r2, tall = d.near(d.size / 2)[1], d.near(d.size * 0.1)[1], d.near(d.size * 0.24)[1], d.near(d.size * rng.uniform(0.25, 0.8))[1]
    r0 = d.near(r2 * 0.6)[1]
    if r0 >= 0.9 * r2 or tall <= 1.2 * t or r2 > 0.6 * R:
        return False
    d.sketch("s0000001", "xz", [(r0, 0.0), (R, 0.0), (R, t), (r2, t), (r2, tall), (r0, tall)])
    d.turned("a0000001", "s0000001")
    solid = pi * ((R * R - r0 * r0) * t + (r2 * r2 - r0 * r0) * (tall - t))
    face = "a0000001.revolve.Face(G s0000001.sketch.Edge.na%06d)"
    dia, n = d.near((R - r2) * 0.3), rng.choice((3, 4, 5, 6, 8, 12))
    at = d.sum((R + r2) / 2)
    if n * dia[1] > 4.5 * at:
        n = 4
    d.sketch("s0000002", on(face % 3), [(at, 0.0)], closed=False)
    base = d.hole("h0000001", "a0000001", "s0000002", dia[0])
    each = pi * dia[1] ** 2 / 4 * t
    solid -= each
    d.boolean(base, "k", solid)
    base = d.add("t0000001", "polar_pattern", base=base, copies=dict(type="features", features=["h0000001"]), axis="z", reversed=False,
                 distribution=dict(type="extent", angle=360), count=n, skip=[])
    solid -= (n - 1) * each
    d.boolean(base, "k", solid)
    k, up = d.near(r0 * 0.4)[1], d.near((r2 - r0) * 0.4)[1]
    if k < 1.2 * r0 and math.hypot(r0 + up, k / 2) < 0.97 * r2:
        way = box_rect(-k / 2, 0.0, k / 2, d.sum(r0, up))
        d.sketch("s0000003", on(face % 5), way)
        base = d.pocket("q0000001", base, "s0000003")
        solid -= (area_of(way) - in_disc(way, r0)) * tall
        d.boolean(base, "k", solid)


def case(d):
    a, b, tall, wall = d.near(d.size)[1], d.near(d.size * rng.uniform(0.5, 0.9))[1], d.near(d.size * rng.uniform(0.25, 0.5)), d.near(d.size * 0.04)
    t = wall[1]
    if t > 0.12 * min(b, tall[1]):
        return False
    d.sketch("s0000001", "xy", box_rect(0.0, 0.0, a, b))
    d.pad("p0000001", "s0000001", tall[0])
    base = d.add("h0000001", "shell", base="p0000001", faces=[TOP % ("p0000001", "s0000001")], thickness=wall[0], direction="inside", join="arc")
    solid = a * b * tall[1] - (a - 2 * t) * (b - 2 * t) * (tall[1] - t)
    r = d.near(d.size * 0.05)[1]
    # The posts free of the walls, or against them, as drawn from the outside.
    off = d.sum(t, r) if rng.random() < 0.25 else d.sum(t, r, d.near(d.size * 0.03)[1])
    d.add("w0000001", "plane", method={"type": "offset", "from": "xy", "distance": wall[0]}, reversed=False)
    d.sketch("s0000002", dict(feature="w0000001", x="+x", reversed=False), circle=(off, off, r))
    high = d.sum(tall[1], -t) if rng.random() < 0.6 else d.near(tall[1] * 0.6)[1]
    base = d.pad("p0000002", "s0000002", high, base=base)
    solid += pi * r * r * high
    d.boolean(base, "f", solid)
    base = d.add("t0000001", "linear_pattern", base=base, copies=dict(type="features", features=["p0000002"]), skip=[],
                 directions=[dict(along=x, reversed=False, distribution=dict(type="spacing", length=d.sum(v, -2 * off)), count=2) for x, v in (("x", a), ("y", b))])
    solid += 3 * pi * r * r * high
    d.boolean(base, "f", solid)
    full = high == d.sum(tall[1], -t)
    if rng.random() < 0.6:
        d.add("w0000002", "plane", method={"type": "offset", "from": "xy", "distance": tall[0]}, reversed=False)
        d.sketch("s0000003", dict(feature="w0000002", x="+x", reversed=False), box_rect(0.0, 0.0, a, b))
        base = d.pad("p0000003", "s0000003", wall[0], base=base)
        solid += a * b * t
        d.boolean(base, "f", solid)
        if full:
            dia = d.near(r * 0.8)
            deep = d.sum(t, d.near(high * 0.5)[1])
            if dia[1] < 1.6 * r and deep < t + high:
                d.sketch("s0000004", on(TOP % ("p0000003", "s0000003")), [(x, y) for x in (off, d.sum(a, -off)) for y in (off, d.sum(b, -off))], closed=False)
                base = d.hole("h0000002", base, "s0000004", dia[0], deep=deep)
                solid -= 4 * pi * dia[1] ** 2 / 4 * deep
                d.boolean(base, "k", solid)


def shaft_(d):
    steps = rng.randint(2, 5)
    solid, base, before, z = 0.0, None, None, 0.0
    made = []
    for k in range(steps):
        r, long = d.near(d.size * rng.uniform(0.06, 0.2))[1], d.near(d.size / steps * rng.uniform(0.6, 1.4))
        s, p = "s000000%d" % (k + 1), "p000000%d" % (k + 1)
        d.sketch(s, "xy" if not k else on(TOP % before), circle=(0.0, 0.0, r))
        base = d.pad(p, s, long[0], base=base)
        solid += pi * r * r * long[1]
        if k:
            d.boolean(p, "f", solid)
        before = (p, s)
        made.append((r, z, long[1]))
        z = d.sum(z, long[1])
    r, z0, long = rng.choice(made)
    deep, wide = d.near(r * 0.12)[1], d.near(long * 0.12)[1]
    if deep < 0.5 * r and wide < 0.6 * long:
        # A ring's groove, from the wall as drawn or from outside it; away from the shoulders,
        # or against one.
        at = z0 if rng.random() < 0.3 else d.sum(z0, d.near(long * 0.2)[1])
        far = r if rng.random() < 0.3 else d.sum(r, d.near(r * 0.3)[1])
        lone = all(abs(at - (q[1] + q[2])) > 1e-9 or q[0] <= r - deep for q in made) and at + wide <= z0 + long
        if lone and (far == r or at > z0 and at + wide < z0 + long):
            d.sketch("s000000g", "xz", box_rect(d.sum(r, -deep), at, far, d.sum(at, wide)))
            base = d.turned("g0000001", "s000000g", "groove", base)
            solid -= pi * (r * r - (r - deep) ** 2) * wide
            d.boolean(base, "k", solid)
    r, z0, long = made[-1]
    dia, deep = d.near(r * 0.8), d.near(long * 0.6)
    if dia[1] < 1.4 * r and deep[1] < 0.95 * long and not (base == "g0000001" and dia[1] / 2 > 0.4 * r):
        d.sketch("s000000h", on(TOP % before), [(0.0, 0.0)], closed=False)
        base = d.hole("h0000001", base, "s000000h", dia[0], deep=deep[0])
        solid -= pi * dia[1] ** 2 / 4 * deep[1]
        d.boolean(base, "k", solid)


def channel(d):
    a, b, t = d.near(d.size * 0.25)[1], d.near(d.size * 0.2)[1], d.near(d.size * 0.02)[1]
    long = d.near(d.size)
    if t > 0.2 * min(a, b):
        return False
    outline = [(0.0, 0.0), (a, 0.0), (a, b), (d.sum(a, -t), b), (d.sum(a, -t), t), (t, t), (t, b), (0.0, b)]
    d.sketch("s0000001", "xz", outline)
    d.pad("p0000001", "s0000001", long[0])
    solid, base = area_of(outline) * long[1], "p0000001"
    # Slots along its floor.
    n = rng.randint(3, 12)
    step = d.near(long[1] / (n + 1))
    w, l = d.near(a * 0.3)[1], d.near(step[1] * 0.5)[1]
    if w < a - 2.5 * t and l < 0.95 * step[1] and n * step[1] + l / 2 < 0.98 * long[1]:
        first = by_centre(w, l, d.sum(a / 2), -step[1])
        first = [(d.sum(x), d.sum(y)) for x, y in first]
        d.sketch("s0000002", on(SIDE % ("p0000001", "s0000001", 5)), first)
        base = d.pocket("q0000001", base, "s0000002")
        each = area_of(first) * t
        solid -= each
        d.boolean(base, "k", solid)
        base = d.add("t0000001", "linear_pattern", base=base, copies=dict(type="features", features=["q0000001"]), skip=[],
                     directions=[dict(along="y", reversed=True, distribution=dict(type="spacing", length=step[0]), count=n)])
        solid -= (n - 1) * each
        d.boolean(base, "k", solid)
    # A plate on one end, its outline the channel's.
    d.sketch("s0000003", on(TOP % ("p0000001", "s0000001")), box_rect(0.0, 0.0, a, b))
    more = d.near(d.size * 0.03)
    base = d.pad("p0000002", "s0000003", more[0], base=base)
    solid += a * b * more[1]
    d.boolean(base, "f", solid)


def halves(d):
    w, h, t = d.near(d.size / 2)[1], d.near(d.size * rng.uniform(0.4, 0.9))[1], d.near(d.size * 0.12)
    c = d.near(min(w, h) * 0.3)[1]
    outline = [(0.0, 0.0), (w, 0.0), (w, d.sum(h, -c)), (d.sum(w, -c), h), (0.0, h)]
    d.sketch("s0000001", "xy", outline)
    d.pad("p0000001", "s0000001", t[0])
    solid, base = area_of(outline) * t[1], "p0000001"
    top = on(TOP % ("p0000001", "s0000001"))
    dia = d.near(w * 0.15)
    d.sketch("s0000002", top, [(d.sum(w * 0.5), d.sum(h * 0.3))], closed=False)
    base = d.hole("h0000001", base, "s0000002", dia[0])
    solid -= pi * dia[1] ** 2 / 4 * t[1]
    d.boolean(base, "k", solid)
    # A block over the middle: half of it.
    x, y0, y1, up = d.near(w * 0.25)[1], d.sum(h * 0.5), d.sum(h * 0.8), d.near(t[1] * 1.5)
    d.sketch("s0000003", top, box_rect(0.0, y0, x, y1))
    base = d.pad("p0000002", "s0000003", up[0], base=base)
    solid += x * (y1 - y0) * up[1]
    d.boolean(base, "f", solid)
    base = d.add("m0000001", "mirror", base=base, copies=dict(type="solid"), plane="yz")
    solid *= 2
    d.boolean(base, "f", solid)
    # A hole through the middle, across the joint.
    big = d.near(w * 0.3)
    if big[1] / 2 < 0.4 * h:
        d.sketch("s0000004", top, [(0.0, d.sum(h * 0.25))], closed=False)
        if big[1] / 2 < 0.22 * h and w * 0.5 - dia[1] / 2 > big[1] / 2:
            base = d.hole("h0000002", base, "s0000004", big[0])
            solid -= pi * big[1] ** 2 / 4 * t[1]
            d.boolean(base, "k", solid)


def knob(d):
    R, t = d.near(d.size / 2)[1], d.near(d.size * 0.25)
    n = rng.choice((5, 6, 8, 9, 10, 12, 16, 20))
    w = d.near(4 * R / n * 0.6)[1]
    d.sketch("s0000001", "xy", circle=(0.0, 0.0, R))
    d.pad("p0000001", "s0000001", t[0])
    tooth = box_rect(d.sum(R * 0.8), -w / 2, d.sum(R * 1.15), w / 2)
    if w > 5.0 * 0.8 * R / n:
        return False
    d.sketch("s0000002", "xy", tooth)
    base = d.pad("p0000002", "s0000002", t[0], base="p0000001")
    each = (area_of(tooth) - in_disc(tooth, R)) * t[1]
    solid = pi * R * R * t[1] + each
    d.boolean(base, "f", solid)
    base = d.add("t0000001", "polar_pattern", base=base, copies=dict(type="features", features=["p0000002"]), axis="z", reversed=False,
                 distribution=dict(type="extent", angle=360), count=n, skip=[])
    solid += (n - 1) * each
    d.boolean(base, "f", solid)
    hub, up, dia = d.near(R * 0.35)[1], d.near(t[1] * 0.6), d.near(R * 0.25)
    d.add("w0000001", "plane", method={"type": "offset", "from": "xy", "distance": t[0]}, reversed=False)
    d.sketch("s0000003", dict(feature="w0000001", x="+x", reversed=False), circle=(0.0, 0.0, hub))
    base = d.pad("p0000003", "s0000003", up[0], base=base)
    solid += pi * hub * hub * up[1]
    d.boolean(base, "f", solid)
    if dia[1] < 1.8 * hub:
        d.sketch("s0000004", on(TOP % ("p0000003", "s0000003")), [(0.0, 0.0)], closed=False)
        base = d.hole("h0000001", base, "s0000004", dia[0])
        solid -= pi * dia[1] ** 2 / 4 * (t[1] + up[1])
        d.boolean(base, "k", solid)


def standoff(d):
    s = d.near(d.size * 0.25)[1]  # corner to centre
    tall = d.near(d.size * 0.7)
    points = [(d.found(s * math.cos(math.radians(60 * k + 30))), d.found(s * math.sin(math.radians(60 * k + 30)))) for k in range(6)]
    d.sketch("s0000001", "xy", points)
    d.pad("p0000001", "s0000001", tall[0])
    solid = area_of(points) * tall[1]
    r, up, dia = d.near(s * 0.6)[1], d.near(d.size * 0.3), d.near(s * 0.6)
    d.sketch("s0000002", on(TOP % ("p0000001", "s0000001")), circle=(0.0, 0.0, r))
    base = d.pad("p0000002", "s0000002", up[0], base="p0000001")
    solid += pi * r * r * up[1]
    d.boolean(base, "f", solid)
    if dia[1] < 1.6 * r and r < 0.86 * s:
        d.sketch("s0000003", on(TOP % ("p0000002", "s0000002")), [(0.0, 0.0)], closed=False)
        base = d.hole("h0000001", base, "s0000003", dia[0])
        solid -= pi * dia[1] ** 2 / 4 * (tall[1] + up[1])
        d.boolean(base, "k", solid)
    # A hole across it, square to a flat.
    side = d.near(s * 0.4)
    if side[1] < 0.8 * s:
        apothem = max(p[0] for p in points)
        d.sketch("s0000004", "yz", [(0.0, d.sum(tall[1] / 2))], closed=False)
        d.features[-1]["name"] = "Across"
        before = d.features[-2]["type"] == "hole"
        if not before:
            d.add("h0000002", "hole", base=base, sketch="s0000004", diameter=side[0], head=dict(type="none"), extent=dict(type="through_all", reversed=True))
            if abs(apothem - points[0][0]) < 1e-9 and abs(points[0][0] - points[5][0]) < 1e-9:
                solid -= pi * side[1] ** 2 / 4 * apothem
                d.boolean("h0000002", "k", solid)
            else:
                d.features.pop()
                d.features.pop()
        else:
            d.features.pop()


def pipe(d):
    R, bend, rise, run = d.near(d.size * 0.1)[1], d.near(d.size * 0.35)[1], d.near(d.size * 0.4)[1], d.near(d.size * 0.4)[1]
    r = d.near(R * 0.75)[1]
    if r >= 0.93 * R or bend < 1.5 * R:
        return False
    d.sketch("s0000001", "xy", circle=(0.0, 0.0, R))
    far = d.path("s0000002", rise, bend, run, 90)
    base = d.add("e0000001", "sweep", sketch="s0000001", path="s0000002", orientation="follow")
    long = rise + bend * pi / 2 + run
    solid = pi * R * R * long
    F, t = d.near(R * 1.9)[1], d.near(R * 0.4)
    d.sketch("s0000003", "xy", circle=(0.0, 0.0, F))
    back = rng.random() < 0.5
    base = d.add("p0000001", "pad", base=base, sketch="s0000003", extent=dict(type="one_side", length=t[0], reversed=back))
    solid += pi * (F * F * t[1] - (0 if back else R * R * t[1]))
    if t[1] > rise * 0.9:
        return False
    d.boolean(base, "f", solid)
    d.add("w0000001", "plane", method={"type": "offset", "from": "yz", "distance": d.sum(far[0])}, reversed=False)
    d.sketch("s0000004", dict(feature="w0000001", x="+y", reversed=False), circle=(0.0, d.sum(far[1]), F))
    base = d.pad("p0000002", "s0000004", t[0], base=base)
    solid += pi * F * F * t[1]
    d.boolean(base, "f", solid)
    d.sketch("s0000005", "xy", circle=(0.0, 0.0, r))
    base = d.add("e0000002", "sweep_cut", base=base, sketch="s0000005", path="s0000002", orientation="follow")
    solid -= pi * r * r * long
    d.boolean(base, "k", solid)
    d.made[-1]["room"] = 1e-5 * solid


def slanted_plate(d):
    w = d.near(d.size * 0.5)
    a, t = d.near(d.size)[1], d.near(d.size * 0.08)[1]
    turn = math.radians(rng.choice((30, 45, 60, 35, 52.5)))
    c, s = math.cos(turn), math.sin(turn)
    b = d.near(d.size * 0.7)[1]
    one = box_rect(0.0, 0.0, a, t)
    two = [(d.found(x), d.found(y)) for x, y in ((0, 0), (b * c, b * s), (b * c - t * s, b * s + t * c), (-t * s, t * c))]
    d.sketch("s0000001", "xz", one)
    d.pad("p0000001", "s0000001", w[0])
    d.sketch("s0000002", "xz", two)
    base = d.pad("p0000002", "s0000002", w[0], base="p0000001")
    solid = (area_of(one) + area_of(two) - area_of(shared(one, two) or [(0, 0)])) * w[1]
    d.boolean(base, "f", solid)
    dia = d.near(w[1] * 0.12)
    d.sketch("s0000003", on(SIDE % ("p0000001", "s0000001", 3)), [(d.sum(a * 0.85), d.sum(-w[1] / 4)), (d.sum(a * 0.85), d.sum(-3 * w[1] / 4))], closed=False)
    if t / math.tan(turn / 2) + dia[1] < 0.6 * a and b * c + dia[1] < 0.75 * a:
        base = d.hole("h0000001", base, "s0000003", dia[0])
        solid -= 2 * pi * dia[1] ** 2 / 4 * t
        d.boolean(base, "k", solid)
    else:
        d.features.pop()


def screw(d):
    r, long = d.near(d.size * 0.15), d.near(d.size)
    pitch = d.near(r[1] * 0.35)
    p = pitch[1]
    h = d.sum(round(p * 0.55, 3))
    z0 = d.sum(p)
    turns = rng.randint(3, 6)
    if (turns + 2) * p > 0.9 * long[1] or p < 0.2:
        return False
    d.add("d0000001", "cylinder", position=[0, 0, 0], radius=r[0], height=long[0])
    core = pi * r[1] ** 2 * long[1]
    w = d.sum(round(p * 0.8, 3))
    how = rng.choice(("out", "flush", "add"))
    R = r[1]
    if how == "add":
        points = [(d.sum(R), z0), (d.sum(R, h), d.sum(z0, w / 2)), (d.sum(R), d.sum(z0, w))]
        swept = w * h / 2 * 2 * pi * (R + h / 3) * turns
    else:
        # A groove from the wall, or from a tenth of the pitch outside it, as wide at the wall.
        over = d.sum(round(p * 0.1, 3)) if how == "out" else 0.0
        half = w / 2 * (h + over) / h
        points = [(d.sum(R, over), z0 + w / 2 - half), (d.sum(R, over), z0 + w / 2 + half), (d.sum(R, -h), z0 + w / 2)]
        swept = w * h / 2 * 2 * pi * (R - h / 3) * turns
    d.sketch("s0000001", "xz", points)
    extent = dict(type="pitch_turns", pitch=pitch[0], turns=turns, reversed=False)
    d.add("x0000001", "helix" if how == "add" else "helix_cut", base="d0000001", sketch="s0000001", axis="y_axis", extent=extent, hand="right")
    d.boolean("x0000001", "f" if how == "add" else "k", core + (swept if how == "add" else -swept))
    d.made[-1]["room"] = 1e-5 * core


ORDINARY = {"plate": plate, "bracket": bracket, "flange": flange, "case": case, "shaft": shaft_, "channel": channel,
            "halves": halves, "knob": knob, "standoff": standoff, "pipe": pipe, "slanted-plate": slanted_plate, "screw": screw}


def value(self, held):
    # What a length's field holds, worked out.
    if isinstance(held, str):
        k, n = map(int, re.fullmatch(r"=L \* (\d+) / (\d+)", held).groups())
        return nm(self.size * k / n)
    return held


Part.value = value


def ordinary(each):
    for family, make in ORDINARY.items():
        made = tried = 0
        while made < (each if family != "screw" else each // 2) and tried < 40 * each:
            tried += 1
            style = rng.choice(("whole", "whole", "tenth", "hundredth", "inch", "inch", "share", "share"))
            size = float("%.3g" % 10 ** rng.uniform(1, math.log10(1000 if rng.random() < 0.25 else 300)))
            d = Part(style, size)
            d.exact = rng.random() < 0.7
            if make(d) is False or not d.made:
                continue
            made += 1
            d.places = style
            d.ends(family, made)


if wanted == "fresh":
    fresh(int(os.environ.get("EACH", 12)))
else:
    ordinary(int(os.environ.get("EACH", 90)))
json.dump(manifest, open(os.path.join(out, "manifest.json"), "w"), indent=0)
names = sorted(manifest)
random.Random(1).shuffle(names)
open(os.path.join(out, "order.txt"), "w").write("".join(name + "\n" for name in names))
print(len(manifest), wanted, "documents,", sum(len(m["made"]) for m in manifest.values()), "booleans")
