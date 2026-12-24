# Documents a designer could draw, run as features through `silico check`, each with the
# right volume by hand (hand.py's circular segments, plane geometry elsewhere):
#  join: a barrel with a block padded over half of it, the block's face a hair off the seam
#  near: a straight pocket through the rim's corner, or a hair off it
#  flush: a prism with slanted sides, a second pad or pocket flush with a slanted side, its
#         corners rounded to the document's nanometre
import json, math, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from hand import knob, integ
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'docs2')
os.makedirs(OUT, exist_ok=True)
for f in os.listdir(OUT):
    os.remove(os.path.join(OUT, f))
nm = lambda x: float('%.6f' % x) + 0.0
WANT = {}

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
    def loop(s, pts):
        ids = [s.p(*q) for q in pts]
        for a, b in zip(ids, ids[1:] + ids[:1]):
            s.line(a, b)

def write(name, features, want):
    json.dump({"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": features}, open(os.path.join(OUT, name + '.silico'), 'w'), indent=1)
    WANT[name] = want

# knobs centred on z = 0: (c, r, half height, bore)
KNOBS = {"barrel": (-15, 25, 7, 0), "barrelb": (-15, 25, 7, 3), "ball": (0, 10, 6, 0), "ballb": (0, 10, 6, 3), "r30": (-20, 30, 7, 3)}
def base(c, r, h, bore):
    rim = c + math.sqrt(r * r - h * h)
    s = Sketch("s0000001", "Knob profile", "xz")
    a, b, e, f, m = s.p(bore, -h), s.p(rim, -h), s.p(rim, h), s.p(bore, h), s.p(c, 0)
    s.line(a, b); s.arc(m, b, e); s.line(e, f); s.line(f, a)
    return [s.d, {"id": "r0000001", "type": "revolve", "v": 1, "name": "Knob", "sketch": "s0000001", "axis": "y_axis", "extent": {"type": "one_side", "angle": 360, "reversed": False}}], rim
def box_on(px, py, ang, L, D):
    # a rectangle whose first side runs through (px, py) at ang, to its left
    c, s = math.cos(ang), math.sin(ang)
    return [(px - L * c, py - L * s), (px + L * c, py + L * s), (px + L * c - D * s, py + L * s + D * c), (px - L * c - D * s, py - L * s + D * c)]
def with_cut(b, pts):
    t = Sketch("s0000002", "Cut profile", "xy"); t.loop(pts)
    return b + [t.d, {"id": "q0000001", "type": "pocket", "v": 1, "name": "Cut", "base": "r0000001", "sketch": "s0000002", "extent": {"type": "symmetric", "length": 60}}]
def with_pad(b, pts, length):
    t = Sketch("s0000002", "Block profile", "xy"); t.loop(pts)
    return b + [t.d, {"id": "q0000001", "type": "pad", "v": 1, "name": "Block", "base": "r0000001", "sketch": "s0000002", "extent": {"type": "symmetric", "length": length}}]

# The board's: SPLIT less its split, its wall one arc, and the block turned 3.472959e-5 rad.
S = dict(c=-9.278263841598102, zc=-0.7396065344382875, r=11.804666145939137, a=-0.21079533038032944, b=0.21049785159075318)
def split_base(two):
    at = lambda t: (S['c'] + S['r'] * math.cos(t), S['zc'] + S['r'] * math.sin(t))
    lo, hi = at(S['a']), at(S['b'])
    s = Sketch("s0000001", "Barrel profile", "xz")
    a, b, e, f, m = s.p(1, lo[1]), s.p(*lo), s.p(*hi), s.p(1, hi[1]), s.p(S['c'], S['zc'])
    s.line(a, b)
    if two:
        w = s.p(S['c'] + S['r'], S['zc']); s.arc(m, b, w); s.arc(m, w, e)
    else:
        s.arc(m, b, e)
    s.line(e, f); s.line(f, a)
    return [s.d, {"id": "r0000001", "type": "revolve", "v": 1, "name": "Barrel", "sketch": "s0000001", "axis": "y_axis", "extent": {"type": "one_side", "angle": 360, "reversed": False}}]
rho = lambda z: S['c'] + math.sqrt(S['r'] ** 2 - (z - S['zc']) ** 2)
zlo, zhi = (S['zc'] + S['r'] * math.sin(t) for t in (S['a'], S['b']))
WHOLE = integ(lambda z: math.pi * (rho(z) ** 2 - 1), zlo, zhi)
from hand import seg
# what of the half the block covers sticks out past its far side, D from the axis
def beyond(D):
    f = lambda z: seg(rho(z), D) - seg(1.0, D)
    return integ(f, zlo, zhi, 400) if D < 2.6 else 0.0
H = 17.543904  # 4 H^3 is the board's block
for two in (True, False):
    for turn in (3.472959425395408e-5, 0.0, -3.472959425395408e-5, 1e-5, 1e-6):
        for side in (0, 1):
            for L, D, hgt in ((H, H, 2 * H), (6, 6, 12), (3, 3, 7), (3, 1.2, 7)):
                pts = box_on(0, 0, (math.pi if side else 0.0) + turn, L, D)
                block = 2 * L * D * hgt
                write('join-%s-%s-turn%+.1e-L%g-D%g' % ('split' if two else 'one', 'below' if side else 'above', turn, L, D), with_pad(split_base(two), pts, hgt), (block + WHOLE / 2 + beyond(D), block, WHOLE))
OFFS = (0.0, 1e-6, -1e-6, 5e-6, -5e-6, 1e-5, -1e-5, 2e-5, -2e-5, 5e-5, -5e-5, 1e-4, -1e-4, 1e-3)
for k, (c, r, h, bore) in KNOBS.items():
    b, rim = base(c, r, h, bore)
    whole, _ = knob(c, r, 2 * h, bore, rim)
    for off in OFFS:
        # a block over half the knob, its face `off` above the axis's plane
        _, past = knob(c, r, 2 * h, bore, abs(off))
        above = past if off >= 0 else whole - past
        for L, D, hgt in ((30, 30, 60), (12, 12, 20), (12, 4, 16)):
            out = knob(c, r, 2 * h, bore, off + D)[1] if off + D < rim else 0.0
            write('half-%s-off%+.0e-L%g-D%g' % (k, off, L, D), with_pad(b, box_on(0, off, 0, L, D), hgt), (2 * L * D * hgt + whole - above + out, 2 * L * D * hgt, whole))
        write('halfcut-%s-off%+.0e' % (k, off), with_cut(b, box_on(0, off, 0, 30, 30)), (whole - above, None, whole))
        for deg in (90, 100, 120, 135, 150, 170):
            a = math.radians(deg)
            # the material past the line, on the far side from the axis
            px = rim + off
            d = px * math.sin(a)
            _, p = knob(c, r, 2 * h, bore, d)
            write('near-%s-%d-off%+.0e' % (k, deg, off), with_cut(b, box_on(px, 0, a + math.pi, 40, 40)), (whole - p, None, whole))
# Flush faces on slants: a hexagon-like prism turned `t`, and a pad or pocket on part of a side
for t in (3, 7, 11, 17, 23, 30, 37, 41, 47, 53, 61, 67, 73, 79, 83, 89):
    a = math.radians(t)
    u, v = (math.cos(a), math.sin(a)), (-math.sin(a), math.cos(a))
    P = lambda x, y: (x * u[0] + y * v[0], x * u[1] + y * v[1])
    s1 = Sketch("s0000001", "Plate profile", "xy"); s1.loop([P(-20, -10), P(20, -10), P(20, 10), P(-20, 10)])
    plate = [s1.d, {"id": "r0000001", "type": "pad", "v": 1, "name": "Plate", "sketch": "s0000001", "extent": {"type": "symmetric", "length": 10}}]
    for (x0, x1), hgt in (((-7.3, 4.1), 10), ((-7.3, 4.1), 6), ((-20, 4.1), 10), ((-13.7, 20), 10)):
        n = 'flush-%d-%g-%g-h%g' % (t, x0, x1, hgt)
        write(n + '-pad', with_pad(plate, [P(x0, 10), P(x1, 10), P(x1, 18), P(x0, 18)], hgt), (8000 + (x1 - x0) * 8 * hgt, (x1 - x0) * 8 * hgt, 8000))
        write(n + '-pocket', plate + with_cut([], [P(x0, 4), P(x1, 4), P(x1, 10), P(x0, 10)]), (8000 - (x1 - x0) * 6 * 10, None, 8000))
json.dump(WANT, open(os.path.join(OUT, 'want.json'), 'w'))
print(len(WANT))
