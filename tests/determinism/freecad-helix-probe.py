# The stress test's helices built by FreeCAD 1.1.3's PartDesign AdditiveHelix and
# SubtractiveHelix, each compared with its volume by hand and with the run's own, so the
# generator's sizes are known to be ones FreeCAD builds to the bounds check-helix-hand.py
# holds (docs/ports/helix.md, section 3).
#
# Each case in its own frame: a sketch placed with its x the frame's x and its y the axis,
# its origin on the axis at the height of the profile's centre as FreeCAD takes it (its
# face's box's centre, in the model's axes, so FreeCAD's start offset is 0, as the kernel's
# is), the helix about its V_Axis in pitch-and-turns mode, angle 0, Refine off; a fused or
# cut case's cylinder a PartDesign AdditiveCylinder placed as the run's. Each is compared
# with the run's volume and centre of mass, so FreeCAD's LeftHanded and Reversed are seen
# to mean what the kernel's hand and direction do.
#
# Run on a checkout with the oracle environment, after a stress run:
#   HELIX_RUN=target/occt/stress/run1.json HELIX_DIR=tests/determinism \
#     .pixi/envs/oracle/bin/freecadcmd tests/determinism/freecad-helix-probe.py
import importlib.util
import json
import os
import time

import FreeCAD as App
import Part

V = App.Vector

spec = importlib.util.spec_from_file_location(
    "check", os.path.join(os.environ["HELIX_DIR"], "check-helix-hand.py"))
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)
bits = check.bits


def placement(origin, x, y, z):
    m = App.Matrix(x.x, y.x, z.x, origin.x, x.y, y.y, z.y, origin.y, x.z, y.z, z.z, origin.z, 0, 0, 0, 1)
    return App.Placement(m)


def build(name, n):
    f = [bits(h) for h in n["frame"]]
    o, axis, x = V(*f[0:3]), V(*f[3:6]), V(*f[6:9])
    pts = [bits(h) for h in n["points"]]
    doc = App.newDocument(name)
    body = doc.addObject("PartDesign::Body", "Body")
    if n["op"] != "alone":
        c, start, end = [bits(h) for h in n["cylinder"]]
        seam = V(*[bits(h) for h in n["seam"]])
        cyl = body.newObject("PartDesign::AdditiveCylinder", "Cylinder")
        cyl.Radius = c
        cyl.Height = end - start
        cyl.Refine = False
        y = axis.cross(seam)
        cyl.Placement = placement(o + axis * start, seam, y, axis)
    def at(u, w):
        return o + x * u + axis * w

    if n["profile"] == "disc":
        face = Part.Face(Part.Wire(Part.Circle(at(pts[0], pts[1]), x.cross(axis), pts[2]).toShape()))
    else:
        corners = [at(pts[i], pts[i + 1]) for i in range(0, len(pts), 2)]
        face = Part.Face(Part.makePolygon(corners + corners[:1]))
    zc = (face.BoundBox.Center - o).dot(axis)
    sk = body.newObject("Sketcher::SketchObject", "Profile")
    sk.MapMode = "Deactivated"
    sk.Placement = placement(o + axis * zc, x, axis, x.cross(axis))
    if n["profile"] == "disc":
        sk.addGeometry(Part.Circle(V(pts[0], pts[1] - zc, 0), V(0, 0, 1), pts[2]))
    else:
        local = [V(pts[i], pts[i + 1] - zc, 0) for i in range(0, len(pts), 2)]
        for i in range(len(local)):
            sk.addGeometry(Part.LineSegment(local[i], local[(i + 1) % len(local)]))
    h = body.newObject("PartDesign::SubtractiveHelix" if n["op"] == "cut" else "PartDesign::AdditiveHelix", "Helix")
    h.Profile = sk
    h.ReferenceAxis = (sk, ["V_Axis"])
    h.Mode = 1
    h.Pitch = bits(n["pitch"])
    h.Turns = n["whole"] + bits(n["part"])
    h.Angle = 0
    h.LeftHanded = n["hand"] == "left"
    h.Reversed = n["reversed"] == 1
    h.Refine = False
    t0 = time.time()
    doc.recompute()
    return doc, h, time.time() - t0


run = json.load(open(os.environ["HELIX_RUN"]))
worst = {"alone": 0.0, "fuse": 0.0, "cut": 0.0}
over = 0
for name, entry in sorted(run.items()):
    if not name.startswith("helix"):
        continue
    n = entry["helix"]
    want, helix = check.expected(n)
    doc, h, t = build(name, n)
    s = h.Shape
    if "Invalid" in h.State or s.isNull():
        print("## %s: FreeCAD refused: %s" % (name, h.State))
        over += 1
        continue
    error = (s.Volume - want) / helix
    bound = check.ALONE if n["op"] == "alone" else check.BOOLEAN
    ours = (bits(entry["volume"][0]) - want) / helix if "volume" in entry else float("nan")
    diagonal = s.BoundBox.DiagonalLength
    theirs = s.Solids[0].CenterOfMass if len(s.Solids) == 1 else V(float("nan"), 0, 0)
    centre = V(*[bits(entry[k][0]) for k in ("cx", "cy", "cz")]) if "cx" in entry else V(float("nan"), 0, 0)
    apart = (theirs - centre).Length / diagonal
    worst[n["op"]] = max(worst[n["op"]], abs(error))
    flag = "" if abs(error) <= bound and s.isValid() and len(s.Solids) == 1 and apart <= check.CENTRE else "  OVER"
    over += flag != ""
    print("## %s %-9s %-5s turns %3d+%.3f FreeCAD %+.2e valid %s solids %d counts %d/%d/%d (Silico %+.2e, %s) "
          "centres %.1e of the diagonal apart %.2fs%s" % (
              name, n["profile"], n["op"], n["whole"], bits(n["part"]), error, s.isValid(), len(s.Solids),
              len(s.Faces), len(s.Edges), len(s.Vertexes), ours, entry.get("counts"), apart, t, flag))
    App.closeDocument(doc.Name)
print("## worst of its helix's volume, FreeCAD: alone %.2g, fused %.2g, cut %.2g; %d over their bounds" % (
    worst["alone"], worst["fuse"], worst["cut"], over))
