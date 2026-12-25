# How much of a wrong result is wrong, and how thick it is at its thickest: points asked of the base, the
# tool, and the result Silico made (its own three shapes), first over the whole right solid, then close
# round the wrong ones. A wrong point's depth is its distance to the nearest of all their faces, so twice
# the deepest is the wrong material's thickness there, at least.
import json, os, random, FreeCAD, Part
V = FreeCAD.Vector
def load(p):
    s = Part.Shape(); s.importBinary(p)
    if s.isNull(): raise ValueError('an empty shape read from ' + p)
    return s
for name, path in json.load(open(os.environ['FCA'])):
    out = {'name': name}
    try:
        B, T, G = [load(path + '-%s.bin' % e) for e in ('base', 'tool', 'result')]; d = json.load(open(path + '.silico')); kind = d['features'][-1]['type']; pad = kind in ('pad', 'fuse'); R = random.Random(1)
        def wrong(p):
            b, t = B.isInside(p, 1e-7, False), T.isInside(p, 1e-7, False); want = (b or t) if pad else (b and t) if kind == 'common' else (b and not t); return want != G.isInside(p, 1e-7, False)
        boxes = [B.BoundBox] + ([T.BoundBox] if pad else [G.BoundBox]); lo = [min(getattr(b, a) for b in boxes) for a in ('XMin', 'YMin', 'ZMin')]; hi = [max(getattr(b, a) for b in boxes) for a in ('XMax', 'YMax', 'ZMax')]
        def ask(lo, hi, n): return [p for p in (V(*[R.uniform(a, b) for a, b in zip(lo, hi)]) for _ in range(n)) if wrong(p)]
        n = 30000; bad = ask(lo, hi, n); vol = 1.0
        for a, b in zip(lo, hi): vol *= b - a
        out['points'] = n; out['wrong mm3'] = len(bad) / n * vol; out['mm3 a point'] = vol / n
        if bad:
            l2 = [max(a, min(p[i] for p in bad) - 0.1 * (max(p[i] for p in bad) - min(p[i] for p in bad)) - 1e-3 * (b - a)) for i, (a, b) in enumerate(zip(lo, hi))]; h2 = [min(b, max(p[i] for p in bad) + 0.1 * (max(p[i] for p in bad) - min(p[i] for p in bad)) + 1e-3 * (b - a)) for i, (a, b) in enumerate(zip(lo, hi))]
            more = ask(l2, h2, n); v2 = 1.0
            for a, b in zip(l2, h2): v2 *= b - a
            out['wrong mm3'] = len(more) / n * v2; bad += more; R.shuffle(bad); skins = [Part.makeCompound(z.Faces) for z in (B, T, G)]
            deep = [(min(Part.Vertex(p).distToShape(s)[0] for s in skins), p) for p in bad[:300]]; most, at = max(deep, key=lambda x: x[0]); out['thickest mm'] = 2 * most; out['at'] = [round(c, 4) for c in at]; mid = sorted(x[0] for x in deep); out['half of it thinner than mm'] = 2 * mid[len(mid) // 2]; out['reaches over mm'] = [round(b - a, 4) for a, b in zip(l2, h2)]
    except Exception as x: out['raised'] = repr(x)[:300]
    print('\nFCT ' + json.dumps(out), flush=True)
