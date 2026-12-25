# The designs of natural.py with one-sided tools, as people draw most features: a sketch on the
# origin plane or on the part's own top or bottom plane, swept one way. Each with its right
# volume by hand, by the same slices.
import json, math, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from draw import PARTS, Sketch, widest, nm
from natural import tools, inside, area
def main(folder):
    os.makedirs(folder, exist_ok=True); want = {}; seen = set()
    for k, part in PARTS.items():
        R = widest(part); h = part.hi; whole = inside(part, [(-9 * R, -9 * R), (9 * R, -9 * R), (9 * R, 9 * R), (-9 * R, 9 * R)], part.lo, part.hi)
        # name, type, the sketch's plane (none is z = 0), whether it's reversed, its length: a pad goes up, a pocket down.
        ways = [('pad', 'up', None, False, 1.5 * h), ('pad', 'upflush', None, False, h), ('pad', 'down', None, True, 1.5 * h), ('pocket', 'down', None, False, 1.5 * h), ('pocket', 'up', None, True, 1.5 * h),
                ('pocket', 'top', h, False, h / 2), ('pocket', 'topthrough', h, False, 3 * h), ('pad', 'bottomflush', -h, False, 2 * h)]
        for tool, raw in tools(part).items():
            for places in (6, 4, 3):
                poly = [(round(x, places) + 0.0, round(y, places) + 0.0) for x, y in raw]
                for kind, z, at, reversed_, length in ways:
                    length = nm(length); base = 0.0 if at is None else nm(at); up = (kind == 'pad') != reversed_; za, zb = (base, base + length) if up else (base - length, base); key = (k, tuple(poly), kind, za, zb, base)
                    if key in seen: continue
                    seen.add(key); t = Sketch("s0000002", "Tool profile", "xy"); ids = [t.p(*p) for p in poly]
                    for a, b in zip(ids, ids[1:] + ids[:1]): t.line(a, b)
                    fs = [part.profile, {"id": "r0000001", "type": "revolve", "v": 1, "name": "Part", "sketch": "s0000001", "axis": "y_axis", "extent": {"type": "one_side", "angle": 360, "reversed": False}}]
                    if at is not None:
                        fs.append({"id": "w0000001", "type": "plane", "v": 1, "name": "End", "method": {"type": "offset", "from": "xy", "distance": base}, "reversed": False}); t.d["plane"] = {"feature": "w0000001", "x": "+x", "reversed": False}
                    fs += [t.d, {"id": "q0000001", "type": kind, "v": 1, "name": "Tool", "base": "r0000001", "sketch": "s0000002", "extent": {"type": "one_side", "length": length, "reversed": reversed_}}]
                    common = inside(part, poly, za, zb); solid = area(poly) * (zb - za); n = '%s_%s_%s_%s-%d' % (k, tool.replace('-', '_'), kind, z, places)
                    json.dump({"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": fs}, open('%s/%s.silico' % (folder, n), 'w'))
                    want[n] = {'want': whole + solid - common if kind == 'pad' else whole - common, 'base': whole, 'tool': solid, 'inside': common, 'off': 0}
    json.dump(want, open(folder + '-want.json', 'w')); print('one-sided', len(want))
if __name__ == '__main__': main(sys.argv[1])
