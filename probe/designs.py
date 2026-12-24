# Ordinary designs on a whole revolve, its seam in its sketch's plane (angle 0), cut by
# common features, with FreeCAD 1.1.3's automatic fuzzy value (-1.0) and none (0.0).
import math, sys, time
import FreeCAD, Part
V = FreeCAD.Vector
Z = V(0, 0, 1)

def revolve(points_and_arcs):
    edges = []
    for e in points_and_arcs:
        if len(e) == 2:
            a, b = e
            edges.append(Part.LineSegment(V(a[0], 0, a[1]), V(b[0], 0, b[1])).toShape())
        else:
            a, m, b = e
            edges.append(Part.Arc(V(a[0], 0, a[1]), V(m[0], 0, m[1]), V(b[0], 0, b[1])).toShape())
    face = Part.Face(Part.Wire(edges))
    return face.revolve(V(0, 0, 0), Z, 360)

def walled(c, r, z0, z1, bore, concave=False):
    s = -1 if concave else 1
    rho = lambda z: c + s * math.sqrt(r * r - z * z)
    a, b = (rho(z0), z0), (rho(z1), z1)
    m = (rho((z0 + z1) / 2), (z0 + z1) / 2)
    return revolve([((bore, z0), a), (a, m, b), (b, (bore, z1)), ((bore, z1), (bore, z0))]), a[0], b[0], max(a[0], b[0], m[0])

def straight(r0, r1, z0, z1, bore):
    return revolve([((bore, z0), (r0, z0)), ((r0, z0), (r1, z1)), ((r1, z1), (bore, z1)), ((bore, z1), (bore, z0))]), r0, r1, max(r0, r1)

def shapes():
    yield ("ball-flat-ends R10 rim8 h12",) + walled(0, 10, -6, 6, 0)
    yield ("ball-flat-ends bored3",) + walled(0, 10, -6, 6, 3)
    yield ("barrel R25 O20/O18 h14",) + walled(-15, 25, -7, 7, 0)
    yield ("barrel bored3",) + walled(-15, 25, -7, 7, 3)
    yield ("long barrel R100 O20/O12 h56",) + walled(-90, 100, -28, 28, 0)
    yield ("dome R10 h6",) + walled(0, 10, 0, 6, 0)
    yield ("barrel big O200/O180 h140",) + walled(-150, 250, -70, 70, 30)
    yield ("barrel small O4/O3.6 h2.8",) + walled(-3, 5, -1.4, 1.4, 0.6)
    yield ("bead torus O22/O20 h6",) + walled(6, 5, -3, 3, 3)
    yield ("spool concave O18/O20 h14",) + walled(34, 25, -7, 7, 3, True)
    yield ("cylinder O20 h14",) + straight(10, 10, -7, 7, 0)
    yield ("tube O20 bored3",) + straight(10, 10, -7, 7, 3)
    yield ("cone O20/O16 h10",) + straight(10, 8, 0, 10, 0)

def prism(pts, h):
    w = Part.makePolygon([V(x, y, -h) for x, y in pts] + [V(pts[0][0], pts[0][1], -h)])
    return Part.Face(w).extrude(V(0, 0, 2 * h))

def ngon(n, r, first=0.0):
    p = []
    for i in range(n):
        a = first + 2 * math.pi * i / n
        x, y = r * math.cos(a), r * math.sin(a)
        p.append((round(x, 12), round(y, 12)))
    return p

def half(px, py, ang, L):
    # the material on the left of a line through (px,py) at ang
    c, s = math.cos(ang), math.sin(ang)
    return [(px - L * c, py - L * s), (px + L * c, py + L * s), (px + L * c - 2 * L * s, py + L * s + 2 * L * c), (px - L * c - 2 * L * s, py - L * s + 2 * L * c)]

def cyl(axis, centre, r, h, seam):
    # a cylinder about `axis` through centre, its seam `seam` radians round from its x
    e = Part.Circle(V(0, 0, 0), Z, r).toShape()
    f = Part.Face(Part.Wire([e])).extrude(V(0, 0, 2 * h))
    f.translate(V(0, 0, -h))
    f.rotate(V(0, 0, 0), Z, math.degrees(seam))
    if axis == 'x':  # sketched on YZ: its x is y, its y is z
        f = f.transformGeometry(FreeCAD.Matrix()) if False else f
        f.rotate(V(0, 0, 0), V(1, 1, 1), 120)
    f.translate(V(*centre))
    return f

def tools(r0, r1, wide, box):
    L = 4 * wide
    h = 4 * max(abs(box.ZMin), abs(box.ZMax))
    rim = min(r0, r1)
    q = wide / 10.0
    yield "flat x=rim (tangent to the rim)", prism([(rim, -L), (L, -L), (L, L), (rim, L)], h)
    yield "flat x=0.7wide", prism([(0.7 * wide, -L), (L, -L), (L, L), (0.7 * wide, L)], h)
    yield "hex in the rim, corner on x", prism(ngon(6, rim), h)
    yield "square in the rim, corner on x", prism(ngon(4, rim), h)
    yield "triangle in the rim, corner on x", prism(ngon(3, rim), h)
    yield "octagon in the rim, corner on x", prism(ngon(8, rim), h)
    yield "hex in the wide circle, corner on x", prism(ngon(6, wide), h)
    yield "hex in the rim, flat on x", prism(ngon(6, rim, math.pi / 6), h)
    def outside(pts):
        w = Part.makePolygon([V(x, y, -h) for x, y in pts] + [V(pts[0][0], pts[0][1], -h)])
        o = Part.Wire([Part.Circle(V(0, 0, -h), Z, L).toShape()])
        f = Part.makeFace([o, w], "Part::FaceMakerBullseye")
        return f.extrude(V(0, 0, 2 * h))
    yield "pocket outside a hex in the rim, corner on x", outside(ngon(6, rim))
    yield "pocket outside a square in the rim, corner on x", outside(ngon(4, rim))
    yield "hex 0.8 rim, corner on x", prism(ngon(6, 0.8 * rim), h)
    yield "slot centred 4 wide", prism([(-L, -2 * q), (L, -2 * q), (L, 2 * q), (-L, 2 * q)], h)
    yield "slot y 0..3 across", prism([(-L, 0), (L, 0), (L, 3 * q), (-L, 3 * q)], h)
    yield "slot y 0..3 from the axis out", prism([(0, 0), (L, 0), (L, 3 * q), (0, 3 * q)], h)
    yield "slot y 0..3 x 5..", prism([(5 * q, 0), (L, 0), (L, 3 * q), (5 * q, 3 * q)], h)
    yield "pocket corner at the rim point", prism([(5 * q, 0), (rim, 0), (rim, 4 * q), (5 * q, 4 * q)], h)
    for deg in (100, 120, 135, 150, 170):
        yield "line through the rim point at %d" % deg, prism(half(rim, 0, math.radians(deg), L), h)
    yield "line through the wide point at 135", prism(half(wide, 0, math.radians(135), L), h)
    zm = (box.ZMin + box.ZMax) / 2
    for k in range(4):
        yield "cross hole r3 along x, its seam at %d" % (90 * k), cyl('x', (0, 0, zm), 3 * q, L, k * math.pi / 2)
    yield "axial hole r2 at the rim point", cyl('z', (rim, 0, 0), 2 * q, h, 0)
    yield "axial hole r2 inside, touching the rim point", cyl('z', (rim - 2 * q, 0, 0), 2 * q, h, 0)
    yield "axial hole r2 at 0.6", cyl('z', (6 * q, 0, 0), 2 * q, h, 0)
    yield "coaxial cylinder of the rim's radius", cyl('z', (0, 0, 0), rim, h, 0)
    yield "coaxial cylinder of 0.5", cyl('z', (0, 0, 0), 5 * q, h, 0)
    g = 1.0 * q
    v = revolve([((0.75 * rim, zm), (L, zm - L + 0.75 * rim)), ((L, zm - L + 0.75 * rim), (L, zm + L - 0.75 * rim)), ((L, zm + L - 0.75 * rim), (0.75 * rim, zm))])
    yield "coaxial V groove", v
    s = revolve([((0.8 * rim, zm - g), (L, zm - g)), ((L, zm - g), (L, zm + g)), ((L, zm + g), (0.8 * rim, zm + g)), ((0.8 * rim, zm + g), (0.8 * rim, zm - g))])
    yield "coaxial square groove", s

def turned(s, a):
    t = s.copy()
    if a:
        t.rotate(V(0, 0, 0), Z, math.degrees(a))
    return t

def vol(op, a, b, f):
    try:
        r = getattr(a, op)([b], f)
    except Exception as e:
        return None, 'raised'
    if r.isNull() or not r.Solids:
        return 0.0, 'empty'
    return r.Volume, '%ds%s' % (len(r.Solids), '' if r.isValid() else '!INVALID')

OFF = [0.0, 1e-9, -1e-9, 1e-7, -1e-7, 1e-6, -1e-6, 5e-6, -5e-6, 2e-5, -2e-5, 5e-5, -5e-5, 1e-4, -1e-4, 1e-3]
only = sys.argv[-1] if sys.argv[-1].startswith('only=') else ''
t0 = time.time()
totals = {}
for name, base, r0, r1, wide in shapes():
    box = base.BoundBox
    for tname, tool in tools(r0, r1, wide, box):
        d = base.fuse([tool], 0.0).BoundBox.DiagonalLength
        reach = d * 1e-6 + 2e-7
        refs = {}
        for op in ('cut', 'common', 'fuse'):
            got = [vol(op, turned(base, a), tool, f) for a in (0.7123, 1.9345, 4.0567) for f in (-1.0, 0.0)]
            good = sorted(v for v, s in got if v is not None and 'INVALID' not in s)
            refs[op] = good[len(good) // 2] if good else None
            spread = (good[-1] - good[0]) / max(base.Volume, 1e-30) if good else float('nan')
            if not good or abs(spread) > 1e-7:
                print('REFSPREAD', name, '|', tname, '|', op, got, flush=True)
        for off in OFF:
            b = turned(base, off / min(r0, r1))
            for f in (-1.0, 0.0):
                for op in ('cut', 'common', 'fuse'):
                    v, s = vol(op, b, tool, f)
                    want = refs[op]
                    key = (f, op, off)
                    n = totals.setdefault(key, [0, 0, 0])
                    n[0] += 1
                    if v is None or want is None:
                        print('NOVALUE', name, '|', tname, '|', op, f, off, s, flush=True); n[2] += 1
                        continue
                    rel = (v - want) / (want if op != 'fuse' and want else base.Volume)
                    said = 'INVALID' in s or (s == 'empty' and want > 1e-9 * base.Volume)
                    if abs(rel) > 1e-6 or 'INVALID' in s:
                        n[1 if not said else 2] += 1
                        # said nothing: valid and not empty; a cut that removed nothing is refused by S7
                        nothing = op == 'cut' and abs(v - base.Volume) < 1e-9 * base.Volume
                        print('OFF %s | %s | %s f%+.0f off %+.0e reach %.1e | %.9f want %.9f rel %+.2e %s%s' % (name, tname, op, f, off, reach, v, want, rel, s, ' NOTHING-REMOVED' if nothing else ''), flush=True)
    print('DONE', name, '%.1fs' % (time.time() - t0), flush=True)
for k in sorted(totals):
    print('TOTAL', k, totals[k], flush=True)
print('ALLDONE', flush=True)
