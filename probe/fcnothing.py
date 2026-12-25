# nothing.py's designs in FreeCAD 1.1.3's PartDesign: the base's volume and the result's, measured finely.
import json, os
src = open('probe/fc7.py').read().split("shown = {}; todo")[0]
for a, b in (("    for f in d['features']:\n        if f['type'] == 'sketch':", "    angle = ([f['method']['angle'] for f in d['features'] if f['type'] == 'plane'] + [0])[0]\n    for f in d['features']:\n        if f['type'] == 'plane': continue\n        if f['type'] == 'sketch':"),
             ("planes[f['plane'].upper() + '_Plane']", "planes[('xz' if isinstance(f['plane'], dict) else f['plane']).upper() + '_Plane']"),
             ("s.MapMode = 'FlatFace'\n", "s.MapMode = 'FlatFace'; s.AttachmentOffset = FreeCAD.Placement(V(0, 0, 0), FreeCAD.Rotation(V(0, 1, 0), angle if isinstance(f['plane'], dict) else 0))\n"),
             ("            sketches[f['id']] = s; continue", "            for c in f['circles']: s.addGeometry(Part.Circle(V(*[(p['x'], p['y'], 0) for p in f['points'] if p['id'] == c['center']][0]), V(0, 0, 1), c['radius']), False)\n            sketches[f['id']] = s; continue")):
    assert src.count(a) == 1, a; src = src.replace(a, b)
exec(src)
def fine(z): return sum(s.Volume for s in z.Solids) if not hasattr(z, 'getVolumeWithPrecision') else z.Volume
for name, path in json.load(open(os.environ['FCA'])):
    d = json.load(open(path + '.silico')); out = {'name': name, 'pad': d['features'][-1]['type'] == 'pad'}
    try:
        B, T, Z, f, _ = build(d, False, False); flat = all(type(x.Surface).__name__ == 'Plane' for x in Z.Faces)
        out['got'] = {'v': Z.Volume, 'base': B.Volume, 'solids': len(Z.Solids), 'valid': Z.isValid(), 'faces': len(Z.Faces), 'base faces': len(B.Faces), 'fuzzy': f, 'slack': 0 if flat else 1e-6 * B.Volume}
    except Exception as x: out['raised'] = repr(x)[:200]
    print('FCN', json.dumps(out), flush=True)
