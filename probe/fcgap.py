# Designs Silico refuses and FreeCAD builds: whose part and whose tool make the difference. FreeCAD's own
# two shapes and Silico's own two, crossed four ways in FreeCAD's boolean at its automatic setting.
import json, os, FreeCAD, Part
exec(open('probe/fcnothing.py').read().split('\nfor name, path')[0])
def moved(z, by): z = Part.Shape(z); z.Placement = by.multiply(z.Placement); return z
def load(p):
    s = Part.Shape(); s.importBinary(p)
    if s.isNull(): raise ValueError('an empty shape read from ' + p)
    return s
for name, path in json.load(open(os.environ['FCA'])):
    out = {'name': name}
    try:
        d = json.load(open(path + '.silico')); pad = d['features'][-1]['type'] == 'pad'; own = {}; build(d, own); parts = {'FreeCAD': own['base'], 'Silico': load(path + '-base.bin')}; tools = {'FreeCAD': moved(*own['tool']), 'Silico': load(path + '-tool.bin')}
        for p, B in parts.items():
            for t, T in tools.items():
                try: Z = B.fuse(T, -1.0) if pad else B.cut(T, -1.0); out['part %s, tool %s' % (p, t)] = [Z.Volume, len(Z.Solids), Z.isValid()]
                except Exception as x: out['part %s, tool %s' % (p, t)] = [0, 0, repr(x)[:80]]
    except Exception as x: out['raised'] = repr(x)[:300]
    print('\nFCG ' + json.dumps(out), flush=True)
