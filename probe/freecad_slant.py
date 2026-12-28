# Temporary: the slanted hole in FreeCAD 1.1.3, as PartDesign features and as Part's cut, the
# hole drawn from each quarter turn and slid along the tube, the tube made three ways.
import json, math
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


def counts(r):
    return [len(r.Solids), len(r.Faces), len(r.Edges), len(r.Vertexes)]


def ring(at, n, x, r):
    c = Part.Circle(at, n, r)
    c.XAxis = V(x)
    return Part.Wire([c.toShape()])


def swept(at, n, x, r, half):
    n = V(n); at = V(at) - n * half
    return Part.makeFace([ring(at, n, x, r)], "Part::FaceMakerBullseye").extrude(n * (2 * half))


def features():
    # Pads and pockets, each sketch a Sketcher sketch: FreeCAD at its own settings.
    doc = App.newDocument("slant")
    def sketch(body, circles, placement=None):
        made = body.newObject("Sketcher::SketchObject", "Sketch")
        for x, y, r in circles:
            made.addGeometry(Part.Circle(V(x, y, 0), V(0, 0, 1), r), False)
        if placement:
            made.Placement = placement
        return made
    def both(body, kind, profile, length):
        made = body.newObject("PartDesign::" + kind, kind)
        made.Profile = profile
        made.Length = length
        made.SideType = "Symmetric"
        if kind == "Pocket":
            made.Refine = False
        return made
    for tube in ("ring", "bored"):
        for x, turn, at in (("+x", 0, (0, 50)), ("+y", 90, (50, 0)), ("-x", 180, (0, -50)), ("-y", 270, (-50, 0))):
            for length in (4000, 1200):
                try:
                    body = doc.addObject("PartDesign::Body", "Body")
                    if tube == "ring":
                        both(body, "Pad", sketch(body, [(0, 0, 75), (0, 0, 65)]), 1000)
                    else:
                        both(body, "Pad", sketch(body, [(0, 0, 75)]), 1000)
                        both(body, "Pocket", sketch(body, [(0, 0, 65)]), 1200)
                    turned = App.Placement(V(0, 0, 0), App.Rotation(V(0, 1, 0), 13) * App.Rotation(V(0, 0, 1), turn))
                    pocket = both(body, "Pocket", sketch(body, [(at[0], at[1], 50)], turned), length)
                    doc.recompute()
                    got = pocket.Shape
                    say("pocket", tube=tube, x=x, length=length, state=[str(q) for q in pocket.State],
                        volume=got.Volume, of=got.Volume / (TUBE - COMMON),
                        wrong=abs(got.Volume / (TUBE - COMMON) - 1) > 0.02, valid=got.isValid(), counts=counts(got))
                except Exception as e:
                    say("pocket", tube=tube, x=x, length=length, error=str(e))


def slid():
    s, c = math.sin(math.radians(13)), math.cos(math.radians(13))
    xs = {"+x": (c, 0, -s), "+y": (0, 1, 0), "-x": (-c, 0, s), "-y": (0, -1, 0)}
    z, x0, foot = V(0, 0, 1), V(1, 0, 0), V(0, 0, -500)
    # A ring whose inner circle is drawn as its outer one is, one whose inner circle is drawn
    # about the reversed normal (as Silico draws a hole's), and a disc bored.
    alike = Part.makeFace([ring(foot, z, x0, 75), ring(foot, z, x0, 65)], "Part::FaceMakerBullseye").extrude(z * 1000)
    flipped = Part.makeFace([ring(foot, z, x0, 75), ring(foot, z * -1, x0, 65)], "Part::FaceMakerBullseye").extrude(z * 1000)
    bored = swept((0, 0, 0), z, x0, 75, 500).cut([swept((0, 0, 0), z, x0, 65, 600)], -1.0)
    for name, tube in (("ring", alike), ("ring, its bore reversed", flipped), ("bored", bored)):
        axes = [(round(f.Surface.Radius), [round(q, 6) for q in f.Surface.Axis]) for f in tube.Faces
                if f.Surface.TypeId == "Part::GeomCylinder"]
        for x in xs:
            wrong = []
            for k in range(-12, 13):
                want = TUBE - SLID[abs(k)]
                try:
                    r = tube.cut([swept((0, 50, 2.5 * k), (s, 0, c), xs[x], 50, 2000)], -1.0)
                    if abs(r.Volume / want - 1) > 0.02 or not r.isValid():
                        wrong.append([2.5 * k, round(r.Volume / want, 4), r.isValid()])
                except Exception as e:
                    wrong.append([2.5 * k, str(e)])
            say("slid", tube=name, cylinders=axes, x=x, of=25, n=len(wrong), wrong=wrong[:6])


say("version", version=App.Version()[:3], occt=Part.OCC_VERSION)
for part in (features, slid):
    try:
        part()
    except Exception as e:
        say("failed", part=part.__name__, error=str(e))
