# Each design in FreeCAD 1.1.3's PartDesign, as it is and with its tool swept from the other
# end or its profile's curves given in walking order; then FreeCAD's and Silico's own shapes
# crossed in one boolean at FreeCAD's automatic setting.
import json, math, os, FreeCAD, Part, Sketcher
V = FreeCAD.Vector; D = '/dev/shm/seventh/'; LINE = 1e-3  # right is within 0.1%, as Silico's results are judged
def moved(z, by):
    z = Part.Shape(z); z.Placement = by.multiply(z.Placement); return z
def curves(f, walk):
    at = {p['id']: V(p['x'], p['y'], 0) for p in f['points']}; out = []
    for l in f['lines']: out.append((l['from'], l['to'], Part.LineSegment(at[l['from']], at[l['to']])))
    for a in f['arcs']:
        c, p, q = at[a['center']], at[a['start']], at[a['end']]; r = ((p - c).Length + (q - c).Length) / 2; t0, t1 = math.atan2(p.y - c.y, p.x - c.x), math.atan2(q.y - c.y, q.x - c.x)
        out.append((a['start'], a['end'], Part.ArcOfCircle(Part.Circle(c, V(0, 0, 1), r), t0, t1 if t1 > t0 else t1 + 2 * math.pi)))
    if walk:
        left = out[1:]; done = [out[0]]; at_end = out[0][1]
        while left:
            n = [x for x in left if at_end in x[:2]][0]; left.remove(n); done.append(n); at_end = n[1] if n[0] == at_end else n[0]
        out = done
    return [x[2] for x in out]
def build(d, walk, far):
    doc = FreeCAD.newDocument('k'); body = doc.addObject('PartDesign::Body', 'Body'); planes = {f.Role: f for f in body.Origin.OriginFeatures}; sketches = {}; made = []
    for f in d['features']:
        if f['type'] == 'sketch':
            s = body.newObject('Sketcher::SketchObject', f['id']); s.AttachmentSupport = (planes[f['plane'].upper() + '_Plane'], ['']); s.MapMode = 'FlatFace'
            for g in curves(f, walk and f['id'] == 's0000001'): s.addGeometry(g, False)
            sketches[f['id']] = s; continue
        s = sketches[f['sketch']]; e = f['extent']
        if f['type'] == 'revolve': o = body.newObject('PartDesign::Revolution', f['id']); o.Profile = s; o.ReferenceAxis = (s, ['V_Axis']); o.Angle = 360.0
        else:
            o = body.newObject('PartDesign::Pad' if f['type'] == 'pad' else 'PartDesign::Pocket', f['id']); o.Profile = s; k = e['type']
            if k == 'two_sides':
                o.SideType = 'Two sides'; a, b = e['length'], e['length2']; o.Length, o.Length2 = (b, a) if far else (a, b); o.Reversed = far
            elif k == 'symmetric': o.SideType = 'Symmetric'; o.Length = e['length']
            else:
                o.SideType = 'One side'; o.Reversed = e['reversed']
                if k == 'through_all': o.Type = 'ThroughAll'
                else: o.Length = e['length']
        o.Refine = False; made.append(o)
    doc.recompute(); base, last = made[0], made[-1]; out = (Part.Shape(base.Shape), moved(last.AddSubShape, last.Placement), Part.Shape(last.Shape), last.FuzzyTolerance if hasattr(last, 'FuzzyTolerance') else 0.0, FreeCAD.Placement(last.Placement).inverse()); FreeCAD.closeDocument('k'); return out
def told(z): return [z.Volume, len(z.Solids), z.isValid(), len(z.Faces), len(z.Edges)]
r = lambda x: round(x, 6) + 0.0
def sig(z):
    return ([(type(f.Surface).__name__, f.Orientation, r(f.Area), [r(c) for c in f.CenterOfMass]) for f in z.Faces], [(type(e.Curve).__name__ if not e.Degenerated else 'Degenerated', e.Orientation, [r(c) for c in e.valueAt(e.FirstParameter)], [r(c) for c in e.valueAt(e.LastParameter)]) if not e.Degenerated else 'Degenerated' for e in z.Edges])
def axes(z): return [([r(c) for c in f.Surface.Position], [r(c) for c in f.Surface.value(1, 0) - f.Surface.value(0, 0)], [r(c) for c in f.Surface.Axis]) for f in z.Faces if type(f.Surface).__name__ == 'Plane']
def load(p):
    s = Part.Shape(); s.importBinary(p)
    if s.isNull(): raise ValueError('an empty shape read from %s, %d bytes' % (p, os.path.getsize(p)))
    return s
# Everything OCCT may read of a shape, a line an element, in the shape's own order.
def lines(z):
    out = []
    for i, f in enumerate(z.Faces):
        q = f.Surface; t = type(q).__name__; w = [r(c) for c in f.ParameterRange]
        out.append('F%d %s %s tol %.3g range %s at %s u %s axis %s' % (i, t, f.Orientation[0], f.Tolerance, w, [r(c) for c in q.value(0, 0)], [r(c) for c in q.tangent(0, 0)[0]] if t == 'Plane' else '', [r(c) for c in q.Axis] if hasattr(q, 'Axis') else ''))
    for i, e in enumerate(z.Edges):
        if e.Degenerated: out.append('E%d degenerated' % i); continue
        out.append('E%d %s %s tol %.3g range %s from %s to %s' % (i, type(e.Curve).__name__, e.Orientation[0], e.Tolerance, [r(c) for c in e.ParameterRange], [r(c) for c in e.valueAt(e.FirstParameter)], [r(c) for c in e.valueAt(e.LastParameter)]))
    for i, v in enumerate(z.Vertexes): out.append('V%d tol %.3g at %s' % (i, v.Tolerance, [r(c) for c in v.Point]))
    return out
# Which way the edges along Z run, and how high the shape reaches.
def way(z):
    up = [e.valueAt(e.LastParameter).z - e.valueAt(e.FirstParameter).z for e in z.Edges if not e.Degenerated and type(e.Curve).__name__ == 'Line' and abs(e.valueAt(e.LastParameter).x - e.valueAt(e.FirstParameter).x) + abs(e.valueAt(e.LastParameter).y - e.valueAt(e.FirstParameter).y) < 1e-9]
    b = z.BoundBox; return ['up %d down %d' % (sum(u > 0 for u in up), sum(u < 0 for u in up)), round(b.ZMin, 4), round(b.ZMax, 4)]
# The tool built from its corners, one thing changed at a time: the profile's plane (found from
# its edges as FreeCAD's face maker finds it, or the sketch's own as Silico gives it), the end
# it's swept from, the way round its corners, and which corner comes first. Cut from or fused to
# Silico's own base, each letter one first corner: R right, x wrong, ! refused by OCCT.
def grid(d, base, how, want):
    s = [f for f in d['features'] if f['type'] == 'sketch'][-1]; e = d['features'][-1]['extent']; at = {p['id']: V(p['x'], p['y'], 0) for p in s['points']}; out = {}
    if s['arcs'] or s.get('circles') or s['plane'] != 'xy' or e['type'] != 'two_sides': return out
    c = [at[l['from']] for l in s['lines']]; lo, hi = (-e['length2'], e['length']) if d['features'][-1]['type'] == 'pad' else (-e['length'], e['length2'])
    for own in (False, True):
        for far in (False, True):
            for back in (False, True):
                got = ''
                for i in range(len(c)):
                    q = c[i:] + c[:i]
                    if back: q = [q[0]] + q[:0:-1]
                    try:
                        w = Part.Wire([Part.makeLine(a, b) for a, b in zip(q, q[1:] + q[:1])])
                        f = Part.Face(Part.Plane(), [w]) if own else Part.makeFace(w, 'Part::FaceMakerBullseye')
                        if own and f.Area < 0: raise ValueError('a face inside out')
                        f = f.copy(); f.translate(V(0, 0, hi if far else lo)); t = f.extrude(V(0, 0, lo - hi if far else hi - lo))
                        if t.Volume < 0: t.reverse()
                        z = getattr(base, how)(t, -1.0); got += 'R' if abs(z.Volume - want) <= LINE * want else 'x'
                    except Exception as x: got += '!'; out.setdefault('why', repr(x)[:120])
                out[('sketch plane' if own else 'found plane') + (', from the far end' if far else ', from the near end') + (', clockwise' if back else '')] = got
    return out
# The base built from its profile's curves, one thing changed at a time: the profile's plane (found
# from the edges, so facing +Y, as FreeCAD's is; or the sketch's own, facing -Y, as Silico's is),
# its curves drawn in the sketch's plane and then placed, as FreeCAD's are, or drawn where they lie,
# as Silico's are, and which curve comes first. Each cut or joined with Silico's own tool.
XZ = FreeCAD.Matrix(1, 0, 0, 0, 0, 0, -1, 0, 0, 1, 0, 0, 0, 0, 0, 1)
def based(d, tool, how, want):
    f = d['features'][0]; out = {}; put = FreeCAD.Placement(XZ)
    if f['plane'] != 'xz': return out
    c = curves(f, True); ways = ('drawn and turned in place', 'drawn, placed, then turned', 'drawn and turned in its own plane, then placed', "and joined in that plane, as FreeCAD does", 'drawn and turned in its own plane, then placed by an exact quarter turn', 'drawn and turned in place, then turned away and back')
    for own in (False, True):
        for way in range(6):
            there = way in (0, 1, 5)  # made where it lies
            got = ''
            for i in range(len(c)):
                try:
                    q = [g.copy() for g in c[i:] + c[:i]]; pl = Part.Plane()
                    if way in (0, 5): [g.transform(XZ) for g in q]
                    if there: pl.transform(XZ)
                    w = Part.Wire([g.toShape() for g in q])
                    if way == 1: w = moved(w, put)
                    a = Part.Face(pl, [w]) if own else Part.makeFace(w, 'Part::FaceMakerBullseye')
                    b = a.revolve(V(0, 0, 0), V(0, 0, 1) if there else V(0, 1, 0), 360)
                    if b.Volume < 0: b.reverse()
                    if way == 2: b = moved(b, put)
                    # FreeCAD's placement is a quaternion, so its quarter turn is out in the last digit; a
                    # matrix of noughts and ones isn't. There and back leaves that last digit and nothing else.
                    if way == 4: b = b.transformed(XZ, copy=False)
                    if way == 5: b = moved(moved(b, put.inverse()), put)
                    z = getattr(b, how)(moved(tool, put.inverse()) if way == 3 else tool, -1.0); got += 'R' if abs(z.Volume - want) <= LINE * want else 'x'
                except Exception as x: got += '!'; out.setdefault('why', repr(x)[:120])
            out[('sketch plane, ' if own else 'found plane, ') + ways[way]] = got
    out['first in Silico'] = sorted([l['id'] for l in f['lines']] + [a['id'] for a in f['arcs']])[0]
    return out
# Silico's own two shapes, both turned together: nothing about the design changes.
TURNS = {'as they are': None, 'a quarter turn about X': (V(1, 0, 0), 90), "a quarter turn back about X, FreeCAD's frame": (V(1, 0, 0), -90), 'a quarter turn about Z': (V(0, 0, 1), 90), 'a half turn about Z': (V(0, 0, 1), 180), 'a third about (1, 1, 1)': (V(1, 1, 1), 120)}
def turned(base, tool, how, want):
    out = {}
    for name, t in TURNS.items():
        try:
            g = FreeCAD.Placement(V(0, 0, 0), FreeCAD.Rotation(*t)) if t else FreeCAD.Placement()
            z = getattr(moved(base, g), how)(moved(tool, g), -1.0); out[name] = 'R' if abs(z.Volume - want) <= LINE * want else 'x'
        except Exception as x: out[name] = '!'
    return out
# Is making the turned part in its sketch's own plane and then placing it a better way to build, or
# does a borderline answer only hang on the last digit? Silico's own part and tool, joined as they
# are; the part turned away and back, twice over by two different turns, which changes its last digits
# and nothing else; taken to its plane by an exact turn and placed again, by FreeCAD's quarter turn
# (a quaternion, out in the last digit) and by an exact one. Then the part made afresh: in place, and
# in its plane and placed each way. Decided before the run: if turning away and back cures as many
# as placing does, and spoils as many, the answer hangs on noise and placing is no better.
def placed(d, base, tool, how):
    f = d['features'][0]; out = {}
    if f['plane'] != 'xz': return out
    put, third = FreeCAD.Placement(XZ), FreeCAD.Placement(V(0, 0, 0), FreeCAD.Rotation(V(1, 1, 1), 120))
    away = FreeCAD.Matrix(1, 0, 0, 0, 0, 0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1)  # XZ's inverse, exact
    c = curves(f, True); made = {}
    def make(own):
        if own not in made:
            q = [g.copy() for g in c]; pl = Part.Plane()
            if not own: [g.transform(XZ) for g in q]; pl.transform(XZ)
            b = Part.Face(pl, [Part.Wire([g.toShape() for g in q])]).revolve(V(0, 0, 0), V(0, 1, 0) if own else V(0, 0, 1), 360)
            if b.Volume < 0: b.reverse()
            made[own] = b
        return made[own]
    ways = {'as it is': lambda: base, 'away and back': lambda: moved(moved(base, put.inverse()), put), 'away and back by a third': lambda: moved(moved(base, third.inverse()), third),
            'taken to its plane and placed as FreeCAD does': lambda: moved(base.transformed(away, copy=True), put), 'taken to its plane and placed exactly': lambda: base.transformed(away, copy=True).transformed(XZ, copy=False),
            'made in place': lambda: make(False), 'made in its plane and placed as FreeCAD does': lambda: moved(make(True), put), 'made in its plane and placed exactly': lambda: make(True).transformed(XZ, copy=False)}
    for w, b in ways.items():
        try: out[w] = told(getattr(b(), how)(tool, -1.0))
        except Exception as x: out.setdefault('why', repr(x)[:160])
    return out
shown = {}; todo = json.load(open(os.environ['FC7']))
for name, path, want, level in todo:
    d = json.load(open(path)); out = {'name': name, 'want': want, 'sig': {}, 'raised': {}}; how = 'fuse' if d['features'][-1]['type'] == 'pad' else 'cut'
    if level == 0:
        try: z = build(d, False, False)[2]; out['pd'] = told(z)
        except Exception as x: out['raised']['pd'] = repr(x)[:200]
        # FreeCAD's answer first, so a crash in what follows doesn't lose it.
        print('FC7', json.dumps(dict(out, part=True)), flush=True); print('AT', name, 'placed', flush=True)
        try:
            files = [D + name + '-near-base.bin', D + name + '-near-tool.bin']; out['bytes'] = sum(os.path.getsize(f) for f in files); two = [load(f) for f in files]
            out['placed'] = placed(d, two[0], two[1], how); [os.remove(f) for f in files]
        except Exception as x: out['raised']['placed'] = repr(x)[:200]
        print('FC7', json.dumps(out), flush=True); continue
    def attempt(k, f):
        print('AT', name, k, flush=True)
        try: out[k] = f(); return out[k]
        except Exception as x: out['raised'][k] = repr(x)[:200]
    if name.startswith('kind-'):
        try:
            _, T, Z, _, _ = build(d, False, False); out['kind'] = {'FreeCAD': way(T), 'Silico': way(load(D + name + '-near-tool.bin')), 'Silico from the far end': way(load(D + name + '-far-tool.bin'))}; out['pd'] = told(Z)
        except Exception as x: out['raised']['kind'] = repr(x)[:200]
        print('FC7', json.dumps(out), flush=True); continue
    built = {}
    for w, a in (('pd', (False, False)), ('pd_far', (False, True)), ('pd_walk', (True, False)), ('pd_walk_far', (True, True))):
        print('AT', name, w, flush=True)
        try: built[w] = build(d, *a); out[w] = told(built[w][2])
        except Exception as x: out['raised'][w] = repr(x)[:200]
    try: st, sb, sf = load(D + name + '-near-tool.bin'), load(D + name + '-near-base.bin'), load(D + name + '-far-tool.bin')
    except Exception as x: out['raised']['load'] = repr(x)[:200]; print('FC7', json.dumps(out), flush=True); continue
    op = lambda a, b, t=-1.0: told(getattr(a, how)(b, t))
    attempt('ss', lambda: op(sb, st)); attempt('s_far', lambda: op(sb, sf)); attempt('ss_none', lambda: op(sb, st, 0.0))
    if 'pd' in built:
        B, T, _, tol, back = built['pd']; out['tol'] = float(tol)
        attempt('ff', lambda: op(moved(B, back), moved(T, back))); attempt('ff_model', lambda: op(B, T)); attempt('fs', lambda: op(B, st)); attempt('sf', lambda: op(sb, T)); attempt('f_far', lambda: op(B, sf))
        attempt('ss_frame', lambda: op(moved(sb, back), moved(st, back))); attempt('s_far_frame', lambda: op(moved(sb, back), moved(sf, back))); attempt('fs_copy', lambda: op(B.copy(), st))
        S = {}
        for a, z in (('B', B), ('sb', sb), ('T', T), ('st', st), ('sf', sf)):
            try: S[a] = lines(z)
            except Exception as x: out['raised']['lines ' + a] = repr(x)[:200]
        if len(S) == 5:
            bare = lambda ls: sorted(l.split(' ', 1)[1] for l in ls)
            out['sig'] = {'base alike': S['B'] == S['sb'], 'base alike but its order': bare(S['B']) == bare(S['sb']), 'tool alike': S['T'] == S['st'], 'far tool alike': S['T'] == S['sf'], 'far tool alike but its order': bare(S['T']) == bare(S['sf'])}
            fam = name.rsplit('-', 1)[0]
            if level > 1 and fam not in shown and len(shown) < 2:
                shown[fam] = 1
                for a, b, what in (('B', 'sb', 'BASE'), ('T', 'sf', 'TOOL')):
                    for x in S[a]:
                        if x not in S[b] and x[0] != 'V': print('SIG', what, name, 'FreeCAD', x, flush=True)
                    for x in S[b]:
                        if x not in S[a] and x[0] != 'V': print('SIG', what, name, 'Silico', x, flush=True)
    if level > 1:
        attempt('turned', lambda: turned(sb, st, how, want)); attempt('grid', lambda: grid(d, sb, how, want)); attempt('based', lambda: based(d, st, how, want))
    print('FC7', json.dumps(out), flush=True)
