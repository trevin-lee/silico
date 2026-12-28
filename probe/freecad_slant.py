# Temporary: the slanted hole in FreeCAD 1.1.3, at its own fuzzy value and with none, the rod
# drawn from each quarter turn, slid along the tube, and as Silico's own solids bit for bit.
import glob, json, math, os
import FreeCAD as App
import Part

V = App.Vector
COMMON = 857818.141121
TUBE = math.pi * (75 ** 2 - 65 ** 2) * 1000
SLID = [857818.141121, 857807.748313, 857777.924238, 857724.516332, 857643.352759,
        857530.849992, 857383.825566, 857199.394409, 856974.904080, 856707.891042,
        856396.049449, 856037.207933, 855629.311778]


def say(what, **k):
    print("P freecad " + what + " " + json.dumps(k), flush=True)


def swept(at, n, x, outer, inner, half):
    n = V(n); at = V(at) - n * half
    def ring(r):
        c = Part.Circle(at, n, r)
        c.XAxis = V(x)
        return Part.Wire([c.toShape()])
    wires = [ring(outer)] + ([ring(inner)] if inner else [])
    return Part.makeFace(wires, "Part::FaceMakerBullseye").extrude(n * (2 * half))


say("version", version=App.Version()[:3], occt=Part.OCC_VERSION)
s, c = math.sin(math.radians(13)), math.cos(math.radians(13))
XS = {"+x": (c, 0, -s), "+y": (0, 1, 0), "-x": (-c, 0, s), "-y": (0, -1, 0)}
tube = swept((0, 0, 0), (0, 0, 1), (1, 0, 0), 75, 65, 500)


def counts(r):
    return [len(r.Solids), len(r.Faces), len(r.Edges), len(r.Vertexes)]


for x in XS:
    for length in (4000, 1200):
        rod = swept((0, 50, 0), (s, 0, c), XS[x], 50, 0, length / 2)
        for op, want in (("common", COMMON), ("cut", TUBE - COMMON), ("fuse", TUBE + math.pi * 2500 * length - COMMON)):
            for fuzzy in (-1.0, 0.0):
                try:
                    r = getattr(tube, op)([rod], fuzzy)
                    say("part", x=x, length=length, op=op, fuzzy=fuzzy, volume=r.Volume, of=r.Volume / want,
                        wrong=abs(r.Volume / want - 1) > 0.02, valid=r.isValid(), counts=counts(r))
                except Exception as e:
                    say("part", x=x, length=length, op=op, fuzzy=fuzzy, error=str(e))

for x in XS:
    for fuzzy in (-1.0, 0.0):
        wrong = []
        for k in range(-12, 13):
            rod = swept((0, 50, 2.5 * k), (s, 0, c), XS[x], 50, 0, 2000)
            want = TUBE - SLID[abs(k)]
            try:
                r = tube.cut([rod], fuzzy)
                if abs(r.Volume / want - 1) > 0.02 or not r.isValid():
                    wrong.append([2.5 * k, round(r.Volume / want, 6), r.isValid()])
            except Exception as e:
                wrong.append([2.5 * k, str(e)])
        say("slid", x=x, fuzzy=fuzzy, of=25, wrong=wrong)

for where in sorted(glob.glob(os.environ.get("SLANT_BREPS", "/nowhere") + "/*")):
    pair = []
    for name in ("tube.bin", "rod.bin"):
        shape = Part.Shape()
        shape.importBinary(os.path.join(where, name))
        pair.append(shape)
    for op in ("cut", "common"):
        for fuzzy in (-1.0, 0.0):
            r = getattr(pair[0], op)([pair[1]], fuzzy)
            say("silico's solids", case=os.path.basename(where), op=op, fuzzy=fuzzy, volume=r.Volume,
                valid=r.isValid(), counts=counts(r))

# As PartDesign features: a pad of the ring, and a pocket of the circle on a turned sketch,
# its x along each of the same axes.
doc = App.newDocument("slant")
for n, (x, turn, at) in enumerate((("+x", 0, (0, 50)), ("+y", 90, (50, 0)), ("-x", 180, (0, -50)), ("-y", 270, (-50, 0)))):
    for length in (4000, 1200):
        body = doc.addObject("PartDesign::Body", "Body")
        ring = body.newObject("Sketcher::SketchObject", "Ring")
        for r in (75, 65):
            ring.addGeometry(Part.Circle(V(0, 0, 0), V(0, 0, 1), r), False)
        pad = body.newObject("PartDesign::Pad", "Pad")
        pad.Profile = ring
        pad.Length = 1000
        pad.SideType = "Symmetric"
        hole = body.newObject("Sketcher::SketchObject", "Hole")
        hole.addGeometry(Part.Circle(V(at[0], at[1], 0), V(0, 0, 1), 50), False)
        hole.Placement = App.Placement(V(0, 0, 0), App.Rotation(V(0, 1, 0), 13) * App.Rotation(V(0, 0, 1), turn))
        pocket = body.newObject("PartDesign::Pocket", "Pocket")
        pocket.Profile = hole
        pocket.Length = length
        pocket.SideType = "Symmetric"
        pocket.Refine = False
        doc.recompute()
        got = pocket.Shape
        say("pocket", x=x, length=length, state=[str(q) for q in pocket.State], volume=got.Volume,
            of=got.Volume / (TUBE - COMMON), wrong=abs(got.Volume / (TUBE - COMMON) - 1) > 0.02,
            valid=got.isValid(), counts=counts(got), pad=pad.Shape.Volume)
