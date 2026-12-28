# Temporary: the slanted hole in FreeCAD 1.1.3, at its own fuzzy value and with none.
import json, math
import FreeCAD as App
import Part

V = App.Vector
COMMON = 857818.141121
TUBE = math.pi * (75 ** 2 - 65 ** 2) * 1000


def swept(at, n, x, outer, inner, half):
    n = V(n); at = V(at) - n * half
    def ring(r):
        c = Part.Circle(at, n, r)
        c.XAxis = V(x)
        return Part.Wire([c.toShape()])
    wires = [ring(outer)] + ([ring(inner)] if inner else [])
    face = Part.makeFace(wires, "Part::FaceMakerBullseye")
    return face.extrude(n * (2 * half))


s, c = math.sin(math.radians(13)), math.cos(math.radians(13))
tube = swept((0, 0, 0), (0, 0, 1), (1, 0, 0), 75, 65, 500)
for length in (4000, 1200):
    rod = swept((0, 50, 0), (s, 0, c), (c, 0, -s), 50, 0, length / 2)
    for op, want in (("common", COMMON), ("cut", TUBE - COMMON), ("fuse", TUBE + math.pi * 2500 * length - COMMON)):
        for fuzzy in (-1.0, 0.0):
            r = getattr(tube, op)([rod], fuzzy)
            print("P freecad " + json.dumps({
                "version": ".".join(App.Version()[:3]), "length": length, "op": op, "fuzzy": fuzzy,
                "volume": r.Volume, "want": want, "valid": r.isValid(), "solids": len(r.Solids),
                "faces": len(r.Faces), "edges": len(r.Edges), "vertices": len(r.Vertexes)}))

# As PartDesign features: a pad of the ring, and a pocket of the circle on a turned sketch.
doc = App.newDocument("slant")
body = doc.addObject("PartDesign::Body", "Body")
ring = body.newObject("Sketcher::SketchObject", "Ring")
for r in (75, 65):
    ring.addGeometry(Part.Circle(V(0, 0, 0), V(0, 0, 1), r), False)
pad = body.newObject("PartDesign::Pad", "Pad")
pad.Profile = ring
pad.Length = 1000
pad.SideType = "Symmetric"
hole = body.newObject("Sketcher::SketchObject", "Hole")
hole.addGeometry(Part.Circle(V(0, 50, 0), V(0, 0, 1), 50), False)
hole.Placement = App.Placement(V(0, 0, 0), App.Rotation(V(0, 1, 0), 13))
pocket = body.newObject("PartDesign::Pocket", "Pocket")
pocket.Profile = hole
pocket.Length = 4000
pocket.SideType = "Symmetric"
pocket.Refine = False
doc.recompute()
print("P freecad pocket " + json.dumps({
    "state": [str(x) for x in pocket.State], "volume": pocket.Shape.Volume, "want": TUBE - COMMON,
    "valid": pocket.Shape.isValid(), "faces": len(pocket.Shape.Faces),
    "pad": pad.Shape.Volume, "fuzzy": getattr(pocket, "FuzzyTolerance", None) and str(pocket.FuzzyTolerance)}))
