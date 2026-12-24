# Builds a drawn document in FreeCAD 1.1.3 as PartDesign features with its default
# preferences (its automatic fuzzy value), unrefined, and prints what each gives.
import json, sys, FreeCAD, Part, Sketcher
V = FreeCAD.Vector
def build(path):
    d = json.load(open(path)); doc = FreeCAD.newDocument('k'); body = doc.addObject('PartDesign::Body', 'Body')
    planes = {f.Role: f for f in body.Origin.OriginFeatures}; sketches = {}; last = None; first = None
    for f in d['features']:
        if f['type'] == 'sketch':
            s = body.newObject('Sketcher::SketchObject', f['id']); s.AttachmentSupport = (planes[f['plane'].upper() + '_Plane'], ['']); s.MapMode = 'FlatFace'
            at = {p['id']: V(p['x'], p['y'], 0) for p in f['points']}
            for l in f['lines']: s.addGeometry(Part.LineSegment(at[l['from']], at[l['to']]), False)
            for a in f['arcs']:
                c, p, q = at[a['center']], at[a['start']], at[a['end']]; r = ((p - c).Length + (q - c).Length) / 2
                import math
                t0, t1 = math.atan2(p.y - c.y, p.x - c.x), math.atan2(q.y - c.y, q.x - c.x)
                s.addGeometry(Part.ArcOfCircle(Part.Circle(c, V(0, 0, 1), r), t0, t1 if t1 > t0 else t1 + 2 * math.pi), False)
            sketches[f['id']] = s; continue
        s = sketches[f['sketch']]; e = f['extent']
        if f['type'] == 'revolve':
            o = body.newObject('PartDesign::Revolution', f['id']); o.Profile = s; o.ReferenceAxis = (s, ['V_Axis']); o.Angle = 360.0
        else:
            o = body.newObject('PartDesign::Pad' if f['type'] == 'pad' else 'PartDesign::Pocket', f['id']); o.Profile = s
            if e['type'] == 'symmetric': o.SideType = 'Symmetric'; o.Length = e['length']
            elif e['type'] == 'two_sides': o.SideType = 'Two sides'; o.Length = e['length']; o.Length2 = e['length2']
            else: o.Length = e['length']
        o.Refine = False; first = first or o; last = o
    doc.recompute(); z = last.Shape
    out = 'base %.9g result %.9g solids %d valid %s state %s' % (first.Shape.Volume, z.Volume, len(z.Solids), z.isValid(), last.getStatusString())
    FreeCAD.closeDocument('k'); return out
for path in open('/dev/shm/third/for-freecad').read().split():
    try: print('FC', path.split('/')[-1][:-7], build(path), flush=True)
    except Exception as x: print('FC', path.split('/')[-1][:-7], 'raised', repr(x)[:200], flush=True)
