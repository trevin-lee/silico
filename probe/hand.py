# Small two-sided designs worked by hand, whose every name and direction is printed.
import json, os, sys
out = sys.argv[1]; os.makedirs(out, exist_ok=True)
def poly(i, pts, plane='xy', holes=()):
    P = [{"id": "pa00000%d" % (k + 1), "x": x, "y": y, "construction": False} for k, (x, y) in enumerate(pts)]; n = len(pts)
    L = [{"id": "na00000%d" % (k + 1), "from": "pa00000%d" % (k + 1), "to": "pa00000%d" % ((k + 1) % n + 1), "construction": False} for k in range(n)]
    C = []
    for k, (x, y, r) in enumerate(holes):
        P.append({"id": "pc00000%d" % (k + 1), "x": x, "y": y, "construction": False}); C.append({"id": "ca00000%d" % (k + 1), "center": "pc00000%d" % (k + 1), "radius": r, "construction": False})
    return {"id": i, "type": "sketch", "v": 1, "name": "S", "plane": plane, "points": P, "lines": L, "circles": C, "arcs": [], "constraints": []}
def rect(x, y, w, h): return [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
def box(i, at, l, w, h): return {"id": i, "type": "box", "v": 1, "name": "B", "position": at, "length": l, "width": w, "height": h}
def two(a, b): return {"type": "two_sides", "length": a, "length2": b}
def one(a, r=False): return {"type": "one_side", "length": a, "reversed": r}
def pad(i, s, e, base=None):
    d = {"id": i, "type": "pad", "v": 1, "name": "P", "sketch": s, "extent": e}
    if base: d["base"] = base
    return d
def pocket(i, base, s, e): return {"id": i, "type": "pocket", "v": 1, "name": "Q", "base": base, "sketch": s, "extent": e}
def cut(i, base, tool): return {"id": i, "type": "cut", "v": 1, "name": "C", "base": base, "tool": tool}
B = [box("bbbbbbbb", [0, 0, -1], 10, 10, 2), poly("ssssssss", rect(1, 2, 4, 3))]
slot = [box("bbbbbbbb", [0, 0, -10], 10, 10, 20), box("tttttttt", [-1, 2, -6], 12, 6, 2), cut("dddddddd", "bbbbbbbb", "tttttttt"), poly("ssssssss", rect(3, 3, 4, 4))]
under = [poly("s0000001", rect(0, 0, 40, 20)), pad("10000001", "s0000001", one(10)), poly("s0000002", rect(10, 5, 10, 10))]
D = {
 'pad-alone': [poly("ssssssss", rect(1, 2, 4, 3)), pad("pppppppp", "ssssssss", two(7, 3))],
 'pad-hole': [poly("ssssssss", rect(0, 0, 40, 20), holes=[(20, 10, 5)]), pad("pppppppp", "ssssssss", two(10, 5))],
 'pad-hole-one': [poly("ssssssss", rect(0, 0, 40, 20), holes=[(20, 10, 5)]), pad("1ppppppp", "ssssssss", one(10))],
 'pad-through-plate': B + [pad("pppppppp", "ssssssss", two(7, 3), "bbbbbbbb")],
 'round-pad-through-plate': [B[0], poly("ssssssss", [], holes=[(5, 5, 3)]), pad("pppppppp", "ssssssss", two(7, 3), "bbbbbbbb")],
 'pocket-through-slot': slot + [pocket("qqqqqqqq", "dddddddd", "ssssssss", two(12, 12))],
 'round-pocket-through-slot': slot[:3] + [poly("ssssssss", [], holes=[(5, 5, 2)]), pocket("qqqqqqqq", "dddddddd", "ssssssss", two(12, 12))],
 'pocket-under': under + [pocket("q0000001", "10000001", "s0000002", two(3, 4))],
 'pocket-through': under + [pocket("q0000001", "10000001", "s0000002", two(3, 14))],
 # A later pad's wall crossing a two-sided pad's side.
 'later': [poly("s0000001", rect(0, 0, 40, 20)), pad("p0000001", "s0000001", two(10, 5)), poly("s0000002", rect(30, 5, 20, 10)), pad("10000002", "s0000002", one(4), "p0000001")],
 # Later features that split a two-sided pad's corner edge and its walls: a groove cut along one side by
 # a box, and by a one-sided pocket on the side face's plane.
 'later-groove': [poly("s0000001", rect(0, 0, 40, 20)), pad("p0000001", "s0000001", two(10, 5)), box("kkkkkkkk", [-1, -1, 1], 60, 6, 3), cut("dddddddd", "p0000001", "kkkkkkkk")],
 'later-pocket': [poly("s0000001", rect(0, 0, 40, 20)), pad("p0000001", "s0000001", two(10, 5)), poly("s0000002", rect(-5, 2, 60, 3), plane="xz"), pocket("10000002", "p0000001", "s0000002", {"type": "symmetric", "length": 12})],
 'later-groove-round': [poly("s0000001", [], holes=[(20, 10, 9)]), pad("p0000001", "s0000001", two(10, 5)), box("kkkkkkkk", [-1, -1, 1], 60, 6, 3), cut("dddddddd", "p0000001", "kkkkkkkk")],
 'later-groove-through-plate': B + [pad("pppppppp", "ssssssss", two(7, 3), "bbbbbbbb"), box("kkkkkkkk", [-1, -1, 3], 60, 4, 2), cut("dddddddd", "pppppppp", "kkkkkkkk")],
 # A boss through a tube: its walls in two pieces, inside the bore and past it.
 'rib-across-tube': [box("bbbbbbbb", [0, 0, -10], 30, 20, 20), box("tttttttt", [5, 5, -11], 20, 10, 22), cut("dddddddd", "bbbbbbbb", "tttttttt"), poly("ssssssss", [(-2, 12), (8, 12), (8, 8), (-2, 8)]), pad("pppppppp", "ssssssss", two(6, 4), "dddddddd")],
}
for n, f in D.items(): json.dump({"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": f}, open('%s/%s.silico' % (out, n), 'w'))
