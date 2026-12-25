# The designs away.py found silently wrong, in FreeCAD 1.1.3's PartDesign; then Silico's own two shapes.
import json, os
src = open('probe/fc7.py').read().split("shown = {}; todo")[0]
for a, b in (("    for f in d['features']:\n        if f['type'] == 'sketch':", "    for f in d['features']:\n        if f['type'] == 'plane': continue\n        if f['type'] == 'sketch':"),
             ("planes[f['plane'].upper() + '_Plane']", "planes[('xz' if isinstance(f['plane'], dict) else f['plane']).upper() + '_Plane']"),
             ("s.MapMode = 'FlatFace'\n", "s.MapMode = 'FlatFace'; s.AttachmentOffset = FreeCAD.Placement(V(0, 0, 0), FreeCAD.Rotation(V(0, 1, 0), 37.7 if isinstance(f['plane'], dict) else 0))\n")):
    assert src.count(a) == 1, a; src = src.replace(a, b)
exec(src)
corners = lambda z: sorted([round(c, 4) + 0.0 for c in v.Point] for v in z.Vertexes)
for name, path, want, base in json.load(open(os.environ['FCA'])):
    d = json.load(open(path + '.silico')); how = 'fuse' if d['features'][-1]['type'] == 'pad' else 'cut'; out = {'name': name, 'raised': {}}
    try: B, T, Z, _, _ = build(d, False, False); out['design'] = told(Z)
    except Exception as x: out['raised']['design'] = repr(x)[:200]
    try:
        b, t = load(path + '-base.bin'), load(path + '-tool.bin'); out['shapes'] = told(getattr(b, how)(t, -1.0)); out['shapes with none'] = told(getattr(b, how)(t, 0.0)); out['overlap'] = told(b.common(t, 0.0)); out['alike'] = [corners(B) == corners(b), corners(T) == corners(t)]
    except Exception as x: out['raised']['shapes'] = repr(x)[:200]
    print('FCA', json.dumps(out), flush=True)
