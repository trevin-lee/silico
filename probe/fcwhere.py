# The wrong material as FreeCAD finds it: the result against the base and tool, by cylindrical sector and by height.
import collections, json, math, os, random, FreeCAD, Part
V = FreeCAD.Vector
def load(p): s = Part.Shape(); s.importBinary(p); return s
for name, path in json.load(open(os.environ['FCA'])):
    out = {'name': name}
    try:
        B, T, G = [load(path + '-%s.bin' % e) for e in ('base', 'tool', 'result')]; pad = json.load(open(path + '.silico'))['features'][-1]['type'] == 'pad'; m = G.CenterOfMass; out['centre of mass'] = [m.x, m.y, m.z]; out['volume'] = G.Volume; R = random.Random(1); b = B.BoundBox; t = T.BoundBox
        lo = [min(getattr(b, a), getattr(t, a)) if pad else getattr(b, a) for a in ('XMin', 'YMin', 'ZMin')]; hi = [max(getattr(b, a), getattr(t, a)) if pad else getattr(b, a) for a in ('XMax', 'YMax', 'ZMax')]; n = 60000; bad = []
        for _ in range(n):
            p = V(*[R.uniform(x, y) for x, y in zip(lo, hi)]); i, j = B.isInside(p, 1e-7, False), T.isInside(p, 1e-7, False); want = (i or j) if pad else (i and not j)
            if want != G.isInside(p, 1e-7, False): bad.append((p, want))
        vol = (hi[0] - lo[0]) * (hi[1] - lo[1]) * (hi[2] - lo[2]); out['missing mm3'] = sum(w for _, w in bad) / n * vol; out['too much mm3'] = sum(not w for _, w in bad) / n * vol; out['by 30 degrees'] = dict(sorted(collections.Counter(int(math.degrees(math.atan2(p.y, p.x)) // 30 * 30) for p, _ in bad).items())); out['radii'] = [min((math.hypot(p.x, p.y) for p, _ in bad), default=0), max((math.hypot(p.x, p.y) for p, _ in bad), default=0)]; out['heights'] = [min((p.z for p, _ in bad), default=0), max((p.z for p, _ in bad), default=0)]; out['wrong points'] = len(bad); out['by angle and height'] = dict(sorted(collections.Counter('%d to %d, %s' % (90 * (math.degrees(math.atan2(p.y, p.x)) // 90), 90 * (math.degrees(math.atan2(p.y, p.x)) // 90) + 90, 'top' if p.z > 0 else 'bottom') for p, _ in bad).items())); mb, mt = B.CenterOfMass, T.CenterOfMass; out['volumes'] = [B.Volume, T.Volume]; out['centres of base and tool'] = [[mb.x, mb.y, mb.z], [mt.x, mt.y, mt.z]]; W = B.fuse(T) if pad else B.cut(T); mw = W.CenterOfMass; out['FreeCAD, no fuzzy value'] = [W.Volume, len(W.Solids), [mw.x, mw.y, mw.z]]; out['faces of the result'] = sorted([[round(c, 3) for c in f.CenterOfMass] + [round(f.Area, 3)] for f in G.Faces])
    except Exception as x: out['raised'] = repr(x)[:300]
    print('\nFCW ' + json.dumps(out), flush=True)
