# nothing.py's designs in FreeCAD 1.1.3's PartDesign, each feature as FreeCAD makes it: the base's volume and the result's.
import json, math, os, FreeCAD, Part, Sketcher
V = FreeCAD.Vector
def build(d, own=None):
    doc = FreeCAD.newDocument('k'); body = doc.addObject('PartDesign::Body', 'Body'); planes = {f.Role: f for f in body.Origin.OriginFeatures}; sketches = {}; made = []; put = {}
    for f in d['features']:
        if f['type'] == 'plane': put[f['id']] = f['method']; continue
        if f['type'] == 'sketch':
            p = f['plane']; m = put[p['feature']] if isinstance(p, dict) else None; s = body.newObject('Sketcher::SketchObject', f['id']); s.AttachmentSupport = (planes[(m['from'] if m else p).upper() + '_Plane'], ['']); s.MapMode = 'FlatFace'
            if m and m['type'] == 'angle': assert m['from'] in ('xz', 'yz') and m['hinge'] == 'z'; s.AttachmentOffset = FreeCAD.Placement(V(0, 0, 0), FreeCAD.Rotation(V(0, 1, 0), m['angle']))
            elif m: assert m['type'] == 'offset' and m['from'] == 'xy'; s.AttachmentOffset = FreeCAD.Placement(V(0, 0, m['distance']), FreeCAD.Rotation())
            at = {q['id']: V(q['x'], q['y'], 0) for q in f['points']}
            if f.get('note', '').startswith('exact '): at.update({i: V(x, y, 0) for i, x, y in json.loads(f['note'][6:])})
            for l in f['lines']: l['construction'] or s.addGeometry(Part.LineSegment(at[l['from']], at[l['to']]), False)
            for a in f['arcs']:
                c, p, q = at[a['center']], at[a['start']], at[a['end']]; r = ((p - c).Length + (q - c).Length) / 2; t0, t1 = math.atan2(p.y - c.y, p.x - c.x), math.atan2(q.y - c.y, q.x - c.x)
                s.addGeometry(Part.ArcOfCircle(Part.Circle(c, V(0, 0, 1), r), t0, t1 if t1 > t0 else t1 + 2 * math.pi), False)
            for c in f['circles']: s.addGeometry(Part.Circle(at[c['center']], V(0, 0, 1), c['radius']), False)
            sketches[f['id']] = s; continue
        s = sketches[f['sketch']]; e = f['extent']
        if f['type'] == 'revolve': o = body.newObject('PartDesign::Revolution', f['id']); o.Profile = s; o.ReferenceAxis = (s, ['V_Axis']); o.Angle = 360.0
        else:
            o = body.newObject('PartDesign::Pad' if f['type'] == 'pad' else 'PartDesign::Pocket', f['id']); o.Profile = s
            if e['type'] == 'two_sides': o.SideType = 'Two sides'; o.Length, o.Length2 = e['length'], e['length2']
            else:
                o.SideType = 'One side'; o.Reversed = e['reversed']
                if e['type'] == 'through_all': o.Type = 'ThroughAll'
                else: o.Length = e['length']
        o.Refine = False; made.append(o)
    doc.recompute(); base, last = made[0], made[-1]; out = Part.Shape(base.Shape), Part.Shape(last.Shape), last.FuzzyTolerance if hasattr(last, 'FuzzyTolerance') else 0.0, last.getStatusString()
    if own is not None: own['base'] = out[0]; own['tool'] = Part.Shape(last.AddSubShape), FreeCAD.Placement(last.Placement)
    FreeCAD.closeDocument('k'); return out
for name, path in json.load(open(os.environ['FCA'])):
    d = json.load(open(path + '.silico')); out = {'name': name, 'pad': d['features'][-1]['type'] == 'pad'}
    try:
        B, Z, f, status = build(d); flat = all(type(x.Surface).__name__ == 'Plane' for x in Z.Faces)
        out['got'] = {'v': Z.Volume, 'base': B.Volume, 'solids': len(Z.Solids), 'valid': Z.isValid(), 'faces': len(Z.Faces), 'base faces': len(B.Faces), 'fuzzy': f, 'status': status, 'slack': 0 if flat else 1e-6 * B.Volume}
    except Exception as x: out['raised'] = repr(x)[:200]
    print('\nFCN ' + json.dumps(out), flush=True)
