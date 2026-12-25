# Draws features as people dimension them: pads and pockets on a revolved part, their sides and
# corners on its centre, its middle planes, its rim, or its widest circle, exactly or typed to
# three or four decimals. No offsets. Each with its right volume by hand: the area a circle and
# a polygon share, added up the height.
import json, math, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from draw import PARTS, Sketch, G, widest, nm
def shared(poly, r):  # the area of a polygon (counter-clockwise) and the disc of radius r about 0
    if r <= 0: return 0.0
    def tri(a, b):
        (x1, y1), (x2, y2) = a, b; dx, dy = x2 - x1, y2 - y1; q = dx * dx + dy * dy
        if q == 0: return 0.0
        sector = lambda p, u: r * r * math.atan2(p[0] * u[1] - p[1] * u[0], p[0] * u[0] + p[1] * u[1]) / 2
        cross = lambda p, u: (p[0] * u[1] - p[1] * u[0]) / 2
        m = -(x1 * dx + y1 * dy) / q; h2 = r * r / q - (x1 * dy - y1 * dx) ** 2 / (q * q)
        if h2 <= 0: return sector(a, b)
        h = math.sqrt(h2); t1, t2 = max(m - h, 0.0), min(m + h, 1.0)
        if t1 >= t2: return sector(a, b)
        p, u = (x1 + t1 * dx, y1 + t1 * dy), (x1 + t2 * dx, y1 + t2 * dy)
        return (sector(a, p) if t1 > 0 else 0.0) + cross(p, u) + (sector(u, b) if t2 < 1 else 0.0)
    return sum(tri(a, b) for a, b in zip(poly, poly[1:] + poly[:1]))
def area(poly): return sum(a[0] * b[1] - a[1] * b[0] for a, b in zip(poly, poly[1:] + poly[:1])) / 2
def inside(part, poly, za, zb):
    za, zb = max(za, part.lo), min(zb, part.hi)
    if zb <= za: return 0.0
    marks = {math.hypot(*p) for p in poly}
    for a, b in zip(poly, poly[1:] + poly[:1]):
        marks.add(abs(a[0] * b[1] - a[1] * b[0]) / math.hypot(b[0] - a[0], b[1] - a[1]))
    cuts = [za] + [t for t in part.turns if za < t < zb] + [zb]; more = []
    for lo, hi in zip(cuts, cuts[1:]):
        zs = [lo + (hi - lo) * i / 64 for i in range(65)]
        for m in marks:
            for p, q in zip(zs, zs[1:]):
                if (part.rho(p) - m) * (part.rho(q) - m) < 0:
                    for _ in range(80):
                        c = (p + q) / 2
                        if (part.rho(p) - m) * (part.rho(c) - m) <= 0: q = c
                        else: p = c
                    more.append(p)
    cuts = sorted(cuts + more); s = 0.0
    for lo, hi in zip(cuts, cuts[1:]):
        if hi <= lo: continue
        for i in range(8):
            a, b = math.pi * i / 8, math.pi * (i + 1) / 8; m, h = (a + b) / 2, (b - a) / 2
            for x, w in G:
                u = m + h * x; s += w * h * math.sin(u) * (hi - lo) / 2 * shared(poly, part.rho((lo + hi) / 2 - (hi - lo) / 2 * math.cos(u)))
    return s - shared(poly, part.bore) * (zb - za)
def tools(part):
    R = widest(part); rim = part.rho(part.hi); q = R / 10; L = 2 * R; out = {}
    turn = lambda p, a: (p[0] * math.cos(a) - p[1] * math.sin(a), p[0] * math.sin(a) + p[1] * math.cos(a))
    box = lambda x0, x1, y0, y1: [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
    for name, c in (('rim', rim), ('wide', R)):
        for n in (3, 4, 6, 8):
            for flats in (False, True):
                k = c / math.cos(math.pi / n) if flats else c
                for corner in (True, False):
                    out['%dgon-%s-%s-%s' % (n, 'flats' if flats else 'corners', name, 'corner0' if corner else 'flat0')] = [(k * math.cos(t), k * math.sin(t)) for t in (2 * math.pi * i / n + (0 if corner else math.pi / n) for i in range(n))]
        for a in (30, 45, 60, 90, 120, 135, 150):
            for side, (lo, hi) in (('left', (0, 3 * q)), ('right', (-3 * q, 0)), ('centred', (-1.5 * q, 1.5 * q))):
                out['rib%d-%s-%s' % (a, side, name)] = [(c + x, y) for x, y in (turn(p, math.radians(a)) for p in box(0, L, lo, hi))]
        for a in (105, 120, 135, 150, 165):
            for side, (lo, hi) in (('in', (0, 2 * L)), ('out', (-2 * L, 0))):
                out['slant%d-%s-%s' % (a, side, name)] = [(c + x, y) for x, y in (turn(p, math.radians(a)) for p in box(-2 * L, 2 * L, lo, hi))]
        out['tab-' + name] = box(c, L, -3 * q, 3 * q); out['side-' + name] = box(c, L, -L, L); out['quarter-' + name] = box(c, L, 0, L)
        out['gusset-' + name] = [(c, 0), (L, 0), (c, R)]; out['gusset2-' + name] = [(c, 0), (L, 0), (L, R)]; out['wedge-' + name] = [(0, 0), (c, 0), (0, c)]
    out.update({'half': box(-L, L, 0, L), 'corner': box(0, L, 0, L), 'slot': box(-L, L, 0, 3 * q), 'key': box(-L, L, -1.5 * q, 1.5 * q), 'keyway': box(0, L, -1.5 * q, 1.5 * q), 'halfx': box(0, L, -L, L), 'block': box(-L / 4, L / 4, 0, L)})
    return out
def main(folder):
    later = folder.rstrip('/') + '-later'; os.makedirs(later, exist_ok=True)
    os.makedirs(folder, exist_ok=True); want = {}; seen = set()
    for k, part in PARTS.items():
        R = widest(part); h = part.hi; whole = inside(part, [(-9 * R, -9 * R), (9 * R, -9 * R), (9 * R, 9 * R), (-9 * R, 9 * R)], part.lo, part.hi)
        for tool, raw in tools(part).items():
            for places in (6, 4, 3):
                poly = [(round(x, places) + 0.0, round(y, places) + 0.0) for x, y in raw]
                for kind, z, up, down in (('pad', 'through', 1.5 * h, 1.5 * h), ('pad', 'low', 1.5 * h, h / 7), ('pad', 'flush', h, h), ('pocket', 'through', 1.5 * h, 1.5 * h), ('pocket', 'floor', 1.5 * h, h / 7)):
                    up, down = nm(up), nm(down); key = (k, tuple(poly), kind, up, down)
                    if key in seen: continue
                    seen.add(key)
                    t = Sketch("s0000002", "Tool profile", "xy"); ids = [t.p(*p) for p in poly]
                    for a, b in zip(ids, ids[1:] + ids[:1]): t.line(a, b)
                    first, second = (up, down) if kind == 'pad' else (down, up)
                    made = {"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": [part.profile, {"id": "r0000001", "type": "revolve", "v": 1, "name": "Part", "sketch": "s0000001", "axis": "y_axis", "extent": {"type": "one_side", "angle": 360, "reversed": False}}, t.d,
                            {"id": "q0000001", "type": kind, "v": 1, "name": "Tool", "base": "r0000001", "sketch": "s0000002", "extent": {"type": "two_sides", "length": first, "length2": second}}]}
                    common = inside(part, poly, -down, up); solid = area(poly) * (up + down)
                    n = '%s_%s_%s_%s-%d' % (k, tool.replace('-', '_'), kind, z, places); json.dump(made, open('%s/%s.silico' % (folder, n), 'w'))
                    if places == 6 and z in ('through', 'flush'):
                        # A later groove across it: a box through the part's x > 0 side, thinner than what's on either side of the plane.
                        made["features"] += [{"id": "k0000001", "type": "box", "v": 1, "name": "Groove", "position": [nm(0.137 * R), nm(-5 * R), nm(-h / 9)], "length": nm(9 * R), "width": nm(10 * R), "height": nm(h / 9 + h / 13)},
                                             {"id": "d0000001", "type": "cut", "v": 1, "name": "Grooved", "base": "q0000001", "tool": "k0000001"}]
                        json.dump(made, open('%s/%s.silico' % (later, n), 'w'))
                    want[n] = {'want': whole + solid - common if kind == 'pad' else whole - common, 'base': whole, 'tool': solid, 'inside': common, 'off': 0}
    json.dump(want, open(folder + '-want.json', 'w')); print('natural', len(want))
if __name__ == '__main__': main(sys.argv[1])
