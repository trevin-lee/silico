# Each design in FreeCAD 1.1.3's PartDesign, as it is and with its tool swept from the other
# end or its profile's curves given in walking order; then FreeCAD's and Silico's own shapes
# crossed in one boolean at FreeCAD's automatic setting.
import json, math, os, FreeCAD, Part, Sketcher
V = FreeCAD.Vector; D = '/dev/shm/seventh/'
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
            o = body.newObject('PartDesign::Pad' if f['type'] == 'pad' else 'PartDesign::Pocket', f['id']); o.Profile = s; o.SideType = 'Two sides'; a, b = e['length'], e['length2']
            o.Length, o.Length2 = (b, a) if far else (a, b); o.Reversed = far
        o.Refine = False; made.append(o)
    doc.recompute(); base, last = made[0], made[-1]; out = (base.Shape.copy(), last.AddSubShape.copy(), last.Shape.copy(), last.FuzzyTolerance); FreeCAD.closeDocument('k'); return out
def told(z): return [z.Volume, len(z.Solids), z.isValid(), len(z.Faces), len(z.Edges)]
r = lambda x: round(x, 6) + 0.0
def sig(z):
    return ([(type(f.Surface).__name__, f.Orientation, r(f.Area), [r(c) for c in f.CenterOfMass]) for f in z.Faces], [(type(e.Curve).__name__ if not e.Degenerated else 'Degenerated', e.Orientation, [r(c) for c in e.valueAt(e.FirstParameter)], [r(c) for c in e.valueAt(e.LastParameter)]) if not e.Degenerated else 'Degenerated' for e in z.Edges])
def axes(z): return [([r(c) for c in f.Surface.Position], [r(c) for c in f.Surface.value(1, 0) - f.Surface.value(0, 0)], [r(c) for c in f.Surface.Axis]) for f in z.Faces if type(f.Surface).__name__ == 'Plane']
def load(p): s = Part.Shape(); s.importBinary(p); return s
shown = set()
for name, path, want in json.load(open(os.environ['FC7'])):
    d = json.load(open(path)); out = {'name': name, 'want': want}; how = 'fuse' if '_pad_' in name else 'cut'
    try:
        B, T, Z, tol = build(d, False, False); out['pd'] = told(Z); out['tol'] = float(tol)
        _, T2, Z2, _ = build(d, False, True); out['pd_far'] = told(Z2)
        B2, _, Z3, _ = build(d, True, False); out['pd_walk'] = told(Z3); out['pd_walk_far'] = told(build(d, True, True)[2])
        sb, st, sf = load(D + name + '-near-base.bin'), load(D + name + '-near-tool.bin'), load(D + name + '-far-tool.bin')
        op = lambda a, b, t=-1.0: told(getattr(a, how)(b, t))
        out['ff'], out['fs'], out['sf'], out['ss'], out['s_far'], out['f_far'], out['ss_none'] = op(B, T), op(B, st), op(sb, T), op(sb, st), op(sb, sf), op(B, sf), op(sb, st, 0.0)
        S = {a: sig(x) for a, x in (('B', B), ('B2', B2), ('sb', sb), ('T', T), ('T2', T2), ('st', st), ('sf', sf))}
        out['sig'] = {'base alike': S['B'] == S['sb'], 'walked base alike': S['B2'] == S['sb'], 'tool alike': S['T'] == S['st'], 'far tool alike': S['T'] == S['sf'], 'planes alike': axes(T) == axes(sf)}
        fam = '_'.join(name.split('_')[0:1] + name.split('_')[1:-1])
        if len(shown) < 2 and fam not in shown and ('hexagon' in name or '6gon_corners_wide' in name or name.startswith('ball_rib') or '_slant' in name):
            shown.add(fam); print('SIG', name, json.dumps({a: S[a] for a in ('B', 'sb', 'T', 'st', 'sf')})[:2800], flush=True); print('SIG AXES', name, json.dumps({'T': axes(T), 'sf': axes(sf), 'B': axes(B), 'sb': axes(sb)})[:1500], flush=True)
    except Exception as x: out['raised'] = repr(x)[:300]; out.setdefault('sig', {}); print('SIG raised', name, repr(x)[:300], flush=True)
    print('FC7', json.dumps(out), flush=True)
