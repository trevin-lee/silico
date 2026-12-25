# Ordinary features drawn on NIST's real parts, at the walls a seam runs along: a block's side
# through the rim's corner on the seam, slanted and square, and one on the wall's middle plane.
# Each boolean with FreeCAD's automatic setting and with none, judged by points whose place in
# the part and in the block is known without a boolean. One file a process: FreeCAD dies on some.
import json, math, os, random, sys, time, FreeCAD, Part
V = FreeCAD.Vector; path = os.environ['NIST_FILE']; name = os.path.basename(path)
say = lambda *a: print('NIST2', name, *a, flush=True)
shape = Part.Shape(); shape.read(path); solid = max(shape.Solids, key=lambda s: s.Volume) if shape.Solids else None
if solid is None: say('no solid'); sys.exit()
setting = 1e-6 * solid.BoundBox.DiagonalLength + 2e-7; whole = solid.Volume; walls = []
for i, f in enumerate(solid.Faces):
    n = type(f.Surface).__name__
    if n == 'Plane': continue
    u0, u1, v0, v1 = f.ParameterRange; t = f.Surface
    try: turned = t.isUClosed() and abs((u1 - u0) - (t.bounds()[1] - t.bounds()[0])) < 1e-6
    except Exception: turned = False
    if not turned: continue
    walls.append((n not in ('Cylinder', 'Cone', 'Sphere'), n, i, f))
say('faces', len(solid.Faces), 'walls with a seam', len(walls), 'of no formula', sum(w[0] for w in walls), 'setting %.3g' % setting, 'valid', solid.isValid())
R = random.Random(3); hard = [w for w in walls if w[0]]; easy = [w for w in walls if not w[0]]; picked = hard[:12] + R.sample(easy, min(6, len(easy)))
def frame(f):
    u0, u1, v0, v1 = f.ParameterRange; out = []
    for v, far in ((v0, v1), (v1, v0)):
        a, b, c = (f.valueAt(u0 + (u1 - u0) * t, v) for t in (0, .25, .5)); m = (a + c) * .5; r = (a - m).Length
        if r < 1e-3 or abs((b - m).Length - r) > 1e-3 * r: continue
        x = (a - m) * (1 / r); y = (b - m) * (1 / r); z = x.cross(y).normalize(); y = z.cross(x); out.append((m, x, y, z, r, a, max((f.valueAt(u0, far) - a).Length, r)))
    return out
def block(m, x, y, z, xs, ys, zs):
    p = lambda i, j: m + x * i + y * j + z * zs[0]
    wire = Part.makePolygon([p(xs[0], ys[0]), p(xs[1], ys[0]), p(xs[1], ys[1]), p(xs[0], ys[1]), p(xs[0], ys[0])]); return Part.Face(wire).extrude(z * (zs[1] - zs[0]))
if os.environ.get('SMOKE'): picked = picked[:1]
start = time.time()
for hardly, kind, i, f in picked:
    for m, x, y, z, r, corner, tall in frame(f)[:2]:
        L, H = 1.5 * r, (-1.2 * tall, 1.2 * tall); drawn = {}
        for a in (105, 135, 165):
            c, s = math.cos(math.radians(a)), math.sin(math.radians(a)); d, n = x * c + y * s, x * -s + y * c
            drawn['slant%d in' % a] = (corner, d, n, z, (-L, L), (0, L), H); drawn['slant%d out' % a] = (corner, d, n, z, (-L, L), (-L, 0), H)
        drawn['tab'] = (m, x, y, z, (r, r + L), (-.3 * r, .3 * r), H); drawn['slot'] = (m, x, y, z, (-2 * r, 2 * r), (0, .3 * r), H); drawn['half'] = (m, x, y, z, (-2 * r, 2 * r), (0, L), H)
        for off in (-1.3, 1.3): drawn['half %+.1f of the setting' % off] = (m + y * (off * setting), x, y, z, (-2 * r, 2 * r), (0, L), H)
        for what, g in drawn.items():
            if time.time() - start > 3000: say('OUT OF TIME'); sys.exit()
            o, X, Y, Z, xs, ys, zs = g; tool = block(*g); room = (xs[1] - xs[0]) * (ys[1] - ys[0]) * (zs[1] - zs[0]); q = random.Random(17); places = []
            if tool.Volume < 0: tool.reverse()
            margin = max(20 * setting, 1e-3 * r)
            for _ in range(160):
                e = [xs, ys, zs]; at = [w[0] - .15 * (w[1] - w[0]) + q.random() * 1.3 * (w[1] - w[0]) for w in e]; p = o + X * at[0] + Y * at[1] + Z * at[2]
                if any(min(abs(t - w[0]), abs(t - w[1])) < margin for t, w in zip(at, e)): continue
                a, b = solid.isInside(p, margin, True), solid.isInside(p, 1e-9, False)
                if a != b: continue
                places.append((p, b, all(w[0] < t < w[1] for t, w in zip(at, e))))
            for op in ('cut', 'fuse'):
                got = {}
                for t in (-1.0, 0.0):
                    then = time.time()
                    try: z_ = getattr(solid, op)(tool, t); took = time.time() - then; bad = sum(z_.isInside(p, 1e-7, False) != ((a and not b) if op == 'cut' else (a or b)) for p, a, b in places); got[t] = (z_.Volume, len(z_.Solids), z_.isValid(), bad, took)
                    except Exception as error: got[t] = (0.0, 0, False, -1, time.time() - then); say('RAISED', kind, i, what, op, t, repr(error)[:100])
                (v, n1, ok1, w1, t1), (v0, n0, ok0, w0, t0) = got[-1.0], got[0.0]; common = abs(whole - v) if op == 'cut' else 0
                print('NISTROW', json.dumps({'file': name, 'hard': hardly, 'wall': kind, 'face': i, 'what': what, 'op': op, 'part': whole, 'tool': room, 'v': v, 'v0': v0, 'solids': n1, 'solids0': n0, 'valid': ok1, 'valid0': ok0, 'points': len(places), 'in both': sum(a and b for _, a, b in places), 'wrong': w1, 'wrong0': w0, 't': t1, 't0': t0}), flush=True)
say('NIST2 DONE')
