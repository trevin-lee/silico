# Writes the drawable designs as Silico documents: a knob revolved from its sketch on XZ, and
# a pocket sketched on XY at its top, through all.
import json, math, os
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'docs')
os.makedirs(OUT, exist_ok=True)
nm = lambda x: float('%.6f' % x) + 0.0

class Sketch:
    def __init__(s, id, name, plane):
        s.d = {"id": id, "type": "sketch", "v": 1, "name": name, "plane": plane, "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []}
    def p(s, x, y):
        id = "p%07d" % (len(s.d["points"]) + 1)
        s.d["points"].append({"id": id, "x": nm(x), "y": nm(y), "construction": False}); return id
    def line(s, a, b):
        s.d["lines"].append({"id": "n%07d" % (len(s.d["lines"]) + 1), "from": a, "to": b, "construction": False})
    def arc(s, c, a, b):
        s.d["arcs"].append({"id": "a%07d" % (len(s.d["arcs"]) + 1), "center": c, "start": a, "end": b, "construction": False})
    def circle(s, c, r):
        s.d["circles"].append({"id": "c%07d" % (len(s.d["circles"]) + 1), "center": c, "radius": nm(r), "construction": False})
    def loop(s, pts):
        ids = [s.p(*q) for q in pts]
        for a, b in zip(ids, ids[1:] + ids[:1]):
            s.line(a, b)

def knob(c, r, h, bore):
    # z from -h to 0, the wall an arc of radius r about (c, -h/2)
    rim = c + math.sqrt(r * r - h * h / 4)
    s = Sketch("s0000001", "Knob profile", "xz")
    a, b = s.p(bore, -h), s.p(rim, -h)
    e, f = s.p(rim, 0), s.p(bore, 0)
    m = s.p(c, -h / 2)
    s.line(a, b); s.arc(m, b, e); s.line(e, f); s.line(f, a)
    return s.d, rim

def ngon(n, r, first=0.0):
    return [(r * math.cos(first + 2 * math.pi * i / n), r * math.sin(first + 2 * math.pi * i / n)) for i in range(n)]

def write(name, c, r, h, bore, cut):
    sk, rim = knob(c, r, h, bore)
    f = [sk, {"id": "r0000001", "type": "revolve", "v": 1, "name": "Knob", "sketch": "s0000001", "axis": "y_axis", "extent": {"type": "one_side", "angle": 360, "reversed": False}}]
    if cut:
        t = Sketch("s0000002", "Cut profile", "xy")
        cut(t, rim)
        f += [t.d, {"id": "q0000001", "type": "pocket", "v": 1, "name": "Cut", "base": "r0000001", "sketch": "s0000002", "extent": {"type": "through_all", "reversed": False}}]
    json.dump({"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": f}, open(os.path.join(OUT, name + '.silico'), 'w'), indent=1)

def outside(n):
    def cut(t, rim):
        t.circle(t.p(0, 0), 2 * rim + 2); t.loop(ngon(n, rim))
    return cut
def flat(t, rim):
    t.loop([(rim, -3 * rim), (3 * rim, -3 * rim), (3 * rim, 3 * rim), (rim, 3 * rim)])
def slot(t, rim):
    t.loop([(5, 0), (3 * rim, 0), (3 * rim, 3), (5, 3)])
def corner(t, rim):
    t.loop([(5, 0), (rim, 0), (rim, 4), (5, 4)])
def centred(t, rim):
    t.loop([(-3 * rim, -2), (3 * rim, -2), (3 * rim, 2), (-3 * rim, 2)])
KNOBS = {"barrel": (-15, 25, 14, 0), "barrel-bored": (-15, 25, 14, 3), "ball": (0, 10, 12, 0), "ball-bored": (0, 10, 12, 3), "ball-10-high": (0, 10, 10, 0), "barrel-R30": (-20, 30, 14, 0), "barrel-R30-bored": (-20, 30, 14, 3)}
CUTS = {"plain": None, "hex": outside(6), "square": outside(4), "octagon": outside(8), "flat": flat, "slot-edge": slot, "corner": corner, "slot-centred": centred}
for k, v in KNOBS.items():
    for c, f in CUTS.items():
        write('%s__%s' % (k, c), *v, f)
print(len(os.listdir(OUT)))
