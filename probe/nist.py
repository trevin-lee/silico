# NIST's parts, read by FreeCAD: how many carry a wall turned all the way round, of what
# surface, and how near another flat face comes to its seam or to the seam's ends.
import glob, math, os, sys, collections, FreeCAD, Part
def named(face):
    s = face.Surface; n = type(s).__name__
    if n == 'Toroid': return 'torus' if s.MajorRadius > s.MinorRadius else 'TURNED ARC (torus reaching its axis)'
    return n
def full(face):
    u0, u1, v0, v1 = face.ParameterRange
    out = []
    try:
        if face.Surface.isUClosed() and abs((u1 - u0) - (face.Surface.bounds()[1] - face.Surface.bounds()[0])) < 1e-6: out.append('u')
    except Exception: pass
    try:
        if face.Surface.isVClosed() and abs((v1 - v0) - (face.Surface.bounds()[3] - face.Surface.bounds()[2])) < 1e-6: out.append('v')
    except Exception: pass
    return out
total = collections.Counter(); parts = collections.Counter(); every = sorted(glob.glob(os.environ['NIST'] + '/*.stp'))
for path in every:
    name = os.path.basename(path)
    try: shape = Part.Shape(); shape.read(path)
    except Exception as x: print('NIST', name, 'unread', repr(x)[:120], flush=True); continue
    box = shape.BoundBox; setting = 1e-6 * box.DiagonalLength + 2e-7
    kinds = collections.Counter(); near = collections.Counter(); smallest = 1e9
    planes = [f for f in shape.Faces if type(f.Surface).__name__ == 'Plane']
    kinds.update('all: ' + named(f) for f in shape.Faces)
    for f in shape.Faces:
        n = named(f)
        if n == 'Plane': continue
        for way in full(f):
            kinds['seamed: ' + n] += 1; u0, u1, v0, v1 = f.ParameterRange
            points = [f.valueAt(u0, v0 + (v1 - v0) * t) for t in (0, .25, .5, .75, 1)] if way == 'u' else [f.valueAt(u0 + (u1 - u0) * t, v0) for t in (0, .25, .5, .75, 1)]
            ends = [Part.Vertex(points[0]), Part.Vertex(points[-1])]
            for g in planes:
                normal = g.Surface.Axis; at = g.Surface.Position; d = [abs((p - at).dot(normal)) for p in points]
                if max(d) > 3 * setting and min(d[0], d[-1]) > 3 * setting: continue
                # Only a flat face that really comes to the seam, not its plane far away.
                touches = [g.distToShape(e)[0] <= 3 * setting for e in ends]
                if max(d) <= 3 * setting and g.distToShape(Part.LineSegment(points[1], points[3]).toShape() if points[1].distanceToPoint(points[3]) > 1e-6 else ends[0])[0] <= 3 * setting:
                    near['a flat face along the seam, %s' % ('on it' if max(d) <= 1e-6 else 'OFF IT')] += 1; smallest = min(smallest, max(d))
                elif any(touches):
                    t = [d[0], d[-1]][0 if touches[0] else 1]
                    square = abs(abs(normal.dot((points[-1] - points[0]).normalize())) - 1) < 1e-9 if points[-1].distanceToPoint(points[0]) > 1e-9 else False
                    near[("a flat face square to the seam at its end (the rim's own)" if square else 'A SLANTED OR SIDE FACE THROUGH THE CORNER') + (', exactly' if t <= 1e-6 else ', off it')] += 1
    turned = sum(v for k, v in kinds.items() if k.startswith('seamed') and not any(k.endswith(x) for x in ('Cylinder', 'Cone', 'Sphere', 'torus')))
    parts['parts'] += 1; parts['with any seamed wall'] += any(k.startswith('seamed') for k in kinds); parts['with a seamed wall OCCT has no formula for'] += turned > 0
    parts['with a face along a seam or through its corner'] += any('along' in k or 'CORNER' in k for k in near); total.update(kinds); total.update(near)
    print('NIST', name, 'solids', len(shape.Solids), 'setting %.3g' % setting, dict(kinds), dict(near), flush=True)
print('NISTALL', dict(parts)); print('NISTALL', dict(total), flush=True)
