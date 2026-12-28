# Temporary (probe/sketch-edit-ids): #844 in FreeCAD 1.1.3, run by freecadcmd on CI. A line
# tangent to a circle, an arc ending at the contact (tangent on the circle there, its end on
# the line), a line closing the profile; the circle moved along the line by a dimension, then
# the line trimmed back to the contact from either side.
import json
import math
import os
import sys

import FreeCAD as App
import Part
import Sketcher

V = App.Vector
out = open(os.environ["PROBE_OUT"], "w")


def build(doc, r, order, old_r):
    s = doc.addObject("Sketcher::SketchObject", "S")
    x = 4 * r
    line = Part.LineSegment(V(0, 0, 0), V(20 * r, 0, 0))
    circle = Part.Circle(V(x, old_r, 0), V(0, 0, 1), old_r)
    arc = Part.ArcOfCircle(Part.Circle(V(x, -0.6 * r, 0), V(0, 0, 1), 0.6 * r), 0.0, math.pi / 2)
    close = Part.LineSegment(V(x + 0.6 * r, -0.6 * r, 0), V(0, 0, 0))
    ids = {}
    for name in order:
        geo = {"line": line, "circle": circle, "arc": arc, "close": close}[name]
        ids[name] = s.addGeometry(geo, name == "circle")
    l, c, a, z = ids["line"], ids["circle"], ids["arc"], ids["close"]
    C = Sketcher.Constraint
    s.addConstraint(C("Coincident", z, 1, a, 1))
    s.addConstraint(C("Coincident", z, 2, l, 1))
    s.addConstraint(C("Horizontal", l))
    s.addConstraint(C("PointOnObject", l, 1, -1))
    s.addConstraint(C("Radius", c, r))
    move = s.addConstraint(C("DistanceX", -1, 1, c, 3, x))
    s.addConstraint(C("Tangent", l, c))
    s.addConstraint(C("PointOnObject", a, 2, l))
    s.addConstraint(C("Tangent", a, 2, c))
    return s, ids, move


def constraint(c):
    return [c.Type, c.First, int(c.FirstPos), c.Second, int(c.SecondPos)]


def once(r, order, shift, side, old_r):
    doc = App.newDocument("P")
    try:
        s, ids, move = build(doc, r, order, old_r)
        first = s.solve()
        moved = 0
        if shift:
            s.setDatum(move, App.Units.Quantity("%.9f mm" % (4 * r + shift)))
            moved = s.solve()
        l, c, a = ids["line"], ids["circle"], ids["arc"]
        p, q = s.getPoint(l, 1), s.getPoint(l, 2)
        along = (q - p).normalize()
        center = s.getPoint(c, 3)
        foot = p + along * (center - p).dot(along)
        held = s.getPoint(a, 2)
        d = (held - foot).dot(along)
        before = {"code": [first, moved], "dof": s.DoF, "redundant": list(s.RedundantConstraints), "off": d,
                  "tangent_by": (center - foot).Length - s.Geometry[c].Radius}
        n = len(s.Geometry)
        pick = foot + along * (side * 1.7 * r)
        try:
            s.trim(l, V(pick.x, pick.y, 0))
        except Exception as e:
            return dict(before, trim="raised %r" % (e,))
        now = [constraint(k) for k in s.Constraints]
        end = 2 if side > 0 else 1
        piece = l
        new, held_now = s.getPoint(piece, end), s.getPoint(a, 2)
        joined = any(k[0] == "Coincident" and {(k[1], k[2]), (k[3], k[4])} == {(piece, end), (a, 2)} for k in now)
        at_cut = [k for k in now if (k[1], k[2]) == (piece, end) or (k[3], k[4]) == (piece, end)]
        gap = (new - held_now).Length
        code = s.solve()
        doc.recompute()
        gap_solved = (s.getPoint(piece, end) - s.getPoint(a, 2)).Length
        wires = [[len(w.Edges), w.isClosed()] for w in s.Shape.Wires]
        return dict(before, trim="made", geometries=[n, len(s.Geometry)], joined=joined, at_cut=at_cut,
                    end_on_line=any(k[0] == "PointOnObject" and (k[1], k[2]) == (a, 2) for k in now),
                    gap=gap, code_after=code, dof_after=s.DoF, redundant_after=list(s.RedundantConstraints), gap_solved=gap_solved,
                    open=len(s.OpenVertices), wires=wires)
    finally:
        App.closeDocument(doc.Name)


orders = {"circle first": ["line", "circle", "arc", "close"], "arc first": ["line", "arc", "circle", "close"]}
tally = {}
for r in (0.5, 5.0, 100.0):
    for name, order in orders.items():
        shifts = [0.0] + [r * k for k in (-2.31, -1.7, -0.93, -0.41, -0.05, 0.0002, 0.13, 0.62, 1.1, 1.94, 2.6, 3.7)]
        for shift in shifts:
            for old_r in (r, 1.3 * r):
                for side in (1, -1):
                    try:
                        got = once(r, order, shift, side, old_r)
                    except Exception as e:
                        got = {"failed": repr(e)}
                    got.update(r=r, order=name, shift=shift, side=side, old_r=old_r)
                    out.write(json.dumps(got) + "\n")
                    exact = "drawn exactly" if not shift and old_r == r else "moved"
                    key = (r, name, exact, got.get("trim", got.get("failed")), got.get("joined"), tuple(sorted(k[0] for k in got.get("at_cut", []))),
                           str(got.get("wires")))
                    row = tally.setdefault(key, [0, [], []])
                    row[0] += 1
                    row[1].append(abs(got.get("off", float("nan"))))
                    row[2].append(got.get("gap_solved", float("nan")))
out.close()
print("FreeCAD", App.Version()[:3])
for key, (n, off, gap) in sorted(tally.items(), key=lambda kv: str(kv[0])):
    off.sort()
    gap.sort()
    print("P844F", n, key, "off the contact %.2e to %.2e" % (off[0], off[-1]), "gap after %.2e to %.2e" % (gap[0], gap[-1]))
sys.stdout.flush()
