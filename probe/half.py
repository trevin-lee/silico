# The half-buried knob in FreeCAD 1.1.3, as PartDesign features (its default preferences:
# the automatic fuzzy value) and as Part booleans with the automatic value and with none.
import math, FreeCAD, Part, Sketcher
V = FreeCAD.Vector
C, R, H = -15.0, 25.0, 7.0
RIM = C + math.sqrt(R * R - H * H)
def knob_edges(at):
    a, b, m = (RIM, -H), (RIM, H), (C + R, 0.0)
    return [((0, -H), a), (a, m, b), (b, (0, H)), ((0, H), (0, -H))]
def features(off, W, D, T):
    doc = FreeCAD.newDocument('k')
    body = doc.addObject('PartDesign::Body', 'Body')
    o = {f.Role: f for f in body.Origin.OriginFeatures}
    s = body.newObject('Sketcher::SketchObject', 'Knob')
    s.AttachmentSupport = (o['XZ_Plane'], ['']); s.MapMode = 'FlatFace'
    for e in knob_edges(None):
        p = [V(x, y, 0) for x, y in e]
        s.addGeometry(Part.LineSegment(*p) if len(p) == 2 else Part.Arc(*p), False)
    r = body.newObject('PartDesign::Revolution', 'Rev')
    r.Profile = s; r.ReferenceAxis = (s, ['V_Axis']); r.Angle = 360.0
    t = body.newObject('Sketcher::SketchObject', 'Block')
    t.AttachmentSupport = (o['XY_Plane'], ['']); t.MapMode = 'FlatFace'
    q = [V(-W, off, 0), V(W, off, 0), V(W, off + D, 0), V(-W, off + D, 0)]
    for i in range(4):
        t.addGeometry(Part.LineSegment(q[i], q[(i + 1) % 4]), False)
    d = body.newObject('PartDesign::Pad', 'Pad')
    d.Profile = t; d.Length = T
    try: d.SideType = 'Symmetric'
    except Exception: d.Midplane = True
    for f in (r, d): f.Refine = False
    doc.recompute()
    z = d.Shape
    out = (r.Shape.Volume, z.Volume, len(z.Solids), z.isValid(), d.isValid(), d.getStatusString(), z.BoundBox.YMin)
    k = r.Shape.copy(); b = Part.Face(Part.makePolygon([p - V(0, 0, T / 2) for p in q + q[:1]])).extrude(V(0, 0, T))
    for name, f in (('auto', -1.0), ('none', 0.0)):
        g = k.fuse([b], f)
        c, x = k.common([b], f), k.cut([b], f)
        out += (name, g.Volume, len(g.Solids), g.isValid(), 'common', c.Volume, 'cut', x.Volume)
    FreeCAD.closeDocument('k')
    return out
for W, D, T in ((12, 12, 20), (30, 30, 60), (12, 4, 16)):
    for off in (0.0, 1e-6, -1e-6, 1e-5, -1e-5, 2e-5, -2e-5, 3e-5, -3e-5, 4e-5, -4e-5, 5e-5, -5e-5, 6e-5, -6e-5, 7e-5, -7e-5, 8e-5, -8e-5, 1e-4, -1e-4, 1.2e-4, -1.2e-4, 1.5e-4, -1.5e-4, 2e-4, -2e-4):
        try: print('HALF', W, D, T, '%+.1e' % off, *features(off, W, D, T), flush=True)
        except Exception as e: print('HALF', W, D, T, off, 'raised', repr(e)[:300], flush=True)
