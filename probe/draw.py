# Draws ordinary features on a revolved part as documents, each with its right volume by
# hand (circular segments added up the height): `chosen/`, the designs the checks are chosen
# on, and `heldout/`, random ones they aren't.
import json, math, os, random, sys
SEAMS = [('SPLIT', 2.618017445836063, 0.5), ('THIN', 2.618017445836063, 0.5), ('SPLIT', 2.9190090845543235, 0.5), ('ONE', 0.22247869149459715, 0.5), ('ONE', 0.1992618307213521, 0.5), ('THIN', 2.8017539808770824, 0.5), ('THIN', 0.3398641693873773, 0.5), ('TORUS', 0.1310706345961507, 0.5), ('SPLIT', 3.141627383184047, 0.0), ('RING', 2.465728127893204e-05, 0.0), ('UNEVEN_TORUS', 0.1253278311680654, 0.5), ('UNEVEN_TORUS', 3.0162648224217277, 0.5), ('SPLIT', 2.942367480629236, 0.5), ('RING', 0.299630282886573, 0.5), ('RING', 2.84196237070322, 0.5), ('THIN', 0.3398659327907121, 0.5), ('THIN', 2.8017267207990812, 0.5), ('THIN', 0.3398369094541219, 0.5), ('THIN', 2.8017557441356713, 0.5)]
nm = lambda x: float('%.6f' % x) + 0.0
def gauss(n):
    out = []
    for i in range(1, n + 1):
        x = math.cos(math.pi * (i - 0.25) / (n + 0.5))
        for _ in range(100):
            p0, p1 = 1.0, x
            for k in range(2, n + 1): p0, p1 = p1, ((2 * k - 1) * x * p1 - (k - 1) * p0) / k
            dp = n * (x * p1 - p0) / (x * x - 1); dx = p1 / dp; x -= dx
            if abs(dx) < 1e-16: break
        out.append((x, 2 / ((1 - x * x) * dp * dp)))
    return out
G = gauss(20)
def seg(q, d):  # the part of a disc of radius q past the line at distance d
    if d >= q: return 0.0
    if d <= -q: return math.pi * q * q
    return q * q * math.acos(d / q) - d * math.sqrt(q * q - d * d)
def integ(f, cuts):
    s = 0.0
    for lo, hi in zip(cuts, cuts[1:]):
        if hi <= lo: continue
        # sine-spaced, so a square root at either end costs nothing
        for i in range(8):
            a = math.pi * i / 8; b = math.pi * (i + 1) / 8; m = (a + b) / 2; h = (b - a) / 2
            for x, w in G:
                u = m + h * x; s += w * h * math.sin(u) * (hi - lo) / 2 * f((lo + hi) / 2 - (hi - lo) / 2 * math.cos(u))
    return s
class Part:  # a wall whose radius at height z is rho(z), bored
    def __init__(s, rho, lo, hi, bore, profile, turns=()): s.rho, s.lo, s.hi, s.bore, s.profile, s.turns = rho, lo, hi, bore, profile, turns
    def past(s, d, za=-1e9, zb=1e9):
        za, zb = max(za, s.lo), min(zb, s.hi)
        if zb <= za: return 0.0
        # split where the wall crosses the line, by bisection on a scan
        cuts = [za] + [t for t in s.turns if za < t < zb] + [zb]; more = []
        for a, b in zip(cuts, cuts[1:]):
            n = 64; zs = [a + (b - a) * i / n for i in range(n + 1)]
            for p, q in zip(zs, zs[1:]):
                if (s.rho(p) - abs(d)) * (s.rho(q) - abs(d)) < 0:
                    for _ in range(80):
                        m = (p + q) / 2
                        if (s.rho(p) - abs(d)) * (s.rho(m) - abs(d)) <= 0: q = m
                        else: p = m
                    more.append(p)
        return integ(lambda z: seg(s.rho(z), d) - seg(s.bore, d), sorted(cuts + more))
class Sketch:
    def __init__(s, id, name, plane): s.d = {"id": id, "type": "sketch", "v": 1, "name": name, "plane": plane, "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []}
    def p(s, x, y):
        id = "p%07d" % (len(s.d["points"]) + 1); s.d["points"].append({"id": id, "x": nm(x), "y": nm(y), "construction": False}); return id
    def line(s, a, b): s.d["lines"].append({"id": "n%07d" % (len(s.d["lines"]) + 1), "from": a, "to": b, "construction": False})
    def arc(s, c, a, b): s.d["arcs"].append({"id": "a%07d" % (len(s.d["arcs"]) + 1), "center": c, "start": a, "end": b, "construction": False})
def arced(c, zc, r, lo, hi, bore, concave=False, split=False):
    k = -1 if concave else 1
    rho = lambda z: c + k * math.sqrt(max(r * r - (z - zc) ** 2, 0.0))
    s = Sketch("s0000001", "Profile", "xz")
    a, b, e, f = s.p(bore, lo), s.p(rho(lo), lo), s.p(rho(hi), hi), s.p(bore, hi); m = s.p(c, zc)
    s.line(a, b)
    if split: w = s.p(c + r, zc); s.arc(m, b, w); s.arc(m, w, e)
    elif concave: s.arc(m, e, b)
    else: s.arc(m, b, e)
    s.line(e, f); s.line(f, a)
    return Part(rho, lo, hi, bore, s.d, (zc,))
def straight(r0, r1, lo, hi, bore):
    rho = lambda z: r0 + (r1 - r0) * (z - lo) / (hi - lo)
    s = Sketch("s0000001", "Profile", "xz")
    a, b, e, f = s.p(bore, lo), s.p(r0, lo), s.p(r1, hi), s.p(bore, hi)
    s.line(a, b); s.line(b, e); s.line(e, f); s.line(f, a)
    return Part(rho, lo, hi, bore, s.d)
def filleted(r, f, lo, hi, bore):  # a plain cylinder, both rims rounded: a ring's quarter each
    rho = lambda z: r if lo + f <= z <= hi - f else r - f + math.sqrt(max(f * f - (z - (hi - f if z > 0 else lo + f)) ** 2, 0.0))
    s = Sketch("s0000001", "Profile", "xz")
    a, b, c, d, e, g = s.p(bore, lo), s.p(r - f, lo), s.p(r, lo + f), s.p(r, hi - f), s.p(r - f, hi), s.p(bore, hi); m, n = s.p(r - f, lo + f), s.p(r - f, hi - f)
    s.line(a, b); s.arc(m, b, c); s.line(c, d); s.arc(n, d, e); s.line(e, g); s.line(g, a)
    return Part(rho, lo, hi, bore, s.d, (lo + f, hi - f))
def slab(d, w, ang, L):  # {d <= n.p <= d + w}, n at a right angle left of `ang`, 2 L long
    c, s = math.cos(ang), math.sin(ang); n = (-s, c)
    at = lambda a, b: (a * c + b * n[0], a * s + b * n[1])
    return [at(-L, d), at(L, d), at(L, d + w), at(-L, d + w)]
def draw(part, kind, d, w, ang, L, up, down):
    # `up` and `down`: how far the tool goes each way from z = 0
    t = Sketch("s0000002", "Tool profile", "xy"); ids = [t.p(*q) for q in slab(d, w, ang, L)]
    for a, b in zip(ids, ids[1:] + ids[:1]): t.line(a, b)
    base = [part.profile, {"id": "r0000001", "type": "revolve", "v": 1, "name": "Part", "sketch": "s0000001", "axis": "y_axis", "extent": {"type": "one_side", "angle": 360, "reversed": False}}, t.d]
    # A pad goes up from the plane, a pocket down.
    first, second = (up, down) if kind != 'pocket' else (down, up)
    extent = {"type": "two_sides", "length": nm(first), "length2": nm(second)}
    whole = part.past(-1e9); inside = part.past(d, -nm(down), nm(up)) - part.past(d + w, -nm(down), nm(up))
    tool = 2 * L * w * (nm(up) + nm(down))
    if kind in ('pad', 'pocket'):
        f = base + [{"id": "q0000001", "type": kind, "v": 1, "name": "Tool", "base": "r0000001", "sketch": "s0000002", "extent": extent}]
    else:
        f = base + [{"id": "q0000001", "type": "pad", "v": 1, "name": "Tool", "sketch": "s0000002", "extent": extent},
                    {"id": "b0000001", "type": kind, "v": 1, "name": "Joined", "base": "r0000001", "tool": "q0000001"}]
    want = {'pad': tool + whole - inside, 'fuse': tool + whole - inside, 'pocket': whole - inside, 'cut': whole - inside, 'common': inside}[kind]
    return {"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": f}, {"want": want, "base": whole, "tool": tool, "inside": inside}
def setting(part, d, w, ang, L, up, down):
    q = slab(d, w, ang, L); r = max(part.rho(part.lo + (part.hi - part.lo) * i / 200) for i in range(201))
    xs = [x for x, _ in q] + [-r, r]; ys = [y for _, y in q] + [-r, r]
    return 1e-6 * math.sqrt((max(xs) - min(xs)) ** 2 + (max(ys) - min(ys)) ** 2 + (max(up, part.hi) - min(-down, part.lo)) ** 2)
def widest(part): return max(part.rho(part.lo + (part.hi - part.lo) * i / 200) for i in range(201))
PARTS = {"barrel": arced(-15, 0, 25, -7, 7, 0), "barrelb": arced(-15, 0, 25, -7, 7, 3), "small": arced(-3, 0, 5, -1.4, 1.4, 0.6), "long": arced(-90, 0, 100, -28, 28, 0),
         "big": arced(-150, 0, 250, -70, 70, 30), "ball": arced(0, 0, 10, -6, 6, 0), "bead": arced(6, 0, 5, -3, 3, 3), "spool": arced(34, 0, 25, -7, 7, 3, True),
         "cylinder": straight(10, 10, -7, 7, 0), "cone": straight(10, 8, -7, 7, 0),
         "round": filleted(10, 2, -7, 7, 0), "roundb": filleted(10, 1, -7, 7, 3)}
def write(folder, name, made, facts):
    json.dump(made, open('%s/%s.silico' % (folder, name), 'w')); facts['name'] = name
    WANT[folder][name] = facts
WANT = {}
def chosen(folder):
    WANT[folder] = {}; OFFS = (0, 0.02, 0.1, 0.25, 0.5, 0.75, 0.9, 1.0, 1.1, 1.2, 1.3, 1.5, 2, 3)
    for k, part in PARTS.items():
        r = widest(part); h = part.hi; rim = min(part.rho(part.lo), part.rho(part.hi)); q = r / 10; L = 1.5 * r; thru = h + 3 * q
        kinds = [("slot", 'pocket', 0, 3 * q, thru, thru), ("floor", 'pocket', 0, 3 * q, thru, h / 7), ("half", 'pocket', 0, L, thru, thru), ("halffloor", 'pocket', 0, L, thru, h / 7),
                 ("boss", 'pad', 0, 3 * q, thru, thru), ("lowboss", 'pad', 0, 3 * q, thru, h / 7), ("block", 'pad', 0, L, thru, thru),
                 ("bodycut", 'cut', 0, 3 * q, thru, h / 7), ("bodycommon", 'common', 0, 3 * q, thru, thru), ("bodycommonhalf", 'common', 0, L, thru, thru), ("bodyfuse", 'fuse', 0, L, thru, thru)]
        kinds += [("rimcut%d" % a, 'pocket', a, 4 * r, thru, thru) for a in (135, 150, 170)] + [("rimpad%d" % a, 'pad', a, 4 * r, thru, thru) for a in (135, 150, 170)]
        kinds += [("capcut%d" % a, 'pocket', -a, 4 * r, thru, thru) for a in (135, 150, 170)] + [("cappad%d" % a, 'pad', -a, 4 * r, thru, thru) for a in (135, 150, 170)]
        for t, kind, a, w, up, down in kinds:
            # A tool past a line through the rim's corner: beyond it (a > 0), or the axis's side of it, leaving a cap (a < 0).
            LL = L if not a else 4 * r; ang = math.radians(a) + math.pi if a > 0 else math.radians(-a); at = lambda off: (rim + off) * math.sin(math.radians(a)) if a else off
            f = setting(part, at(0), w, ang, LL, up, down)
            for m in OFFS:
                for sign in ((1, -1) if m else (1,)):
                    off = nm(sign * m * f)
                    if m and not off: continue
                    made, facts = draw(part, kind, at(off), w, ang, LL, up, down); facts['off'] = sign * m
                    write(folder, '%s-%s-%+.2ff' % (k, t, sign * m), made, facts)
    # The 19 pinned seams, the box turned back about the axis instead of the part.
    A = {"SPLIT": (-9.278263841598102, -0.7396065344382875, 11.804666145939137, -0.21079533038032944, 0.21049785159075318, True), "THIN": (-0.5, 0, 2.0, 0.0, 0.011096220659601431, False),
         "RING": (-0.5, 0, 2.5, -0.5, 0.5, False), "TORUS": (3.0, 0, 1.0, -0.6, 0.6, False), "UNEVEN_TORUS": (3.0, 0, 1.0, -0.4, 0.7, False)}
    A["ONE"] = A["SPLIT"][:5] + (False,)
    for i, (n, start, face) in enumerate(SEAMS):
        c, zc, r, a, b, two = A[n]; part = arced(c, zc, r, zc + r * math.sin(a), zc + r * math.sin(b), 1.0, split=two)
        wide = widest(part); H = 2.02 * math.sqrt(8 * wide * wide + (part.hi - part.lo) ** 2)
        for kind in ('cut', 'common', 'fuse', 'pad', 'pocket'):
            made, facts = draw(part, kind, face, H - face, -start, H, H, H); facts['off'] = 0; write(folder, 'seam%02d%s-%s-pinned' % (i, n, kind), made, facts)
def heldout(folder, count):
    WANT[folder] = {}; R = random.Random(20261224)
    for i in range(count):
        form = R.choice(('arc', 'arc', 'arc', 'ball', 'bead', 'spool', 'cylinder', 'cone')); size = 10 ** R.uniform(0.3, 1.8)
        lo, hi = -size * R.uniform(0.1, 1.0), size * R.uniform(0.1, 1.0); g = lambda a, b: nm(size * R.uniform(a, b)); lo, hi = nm(lo), nm(hi); tall = max(-lo, hi)
        if form == 'arc':
            r = nm(tall * R.uniform(1.15, 6)); c = nm(-r + size * R.uniform(0.9, 1.6))
            if c + math.sqrt(r * r - tall * tall) < 0.4 * size: c = nm(0.6 * size - math.sqrt(r * r - tall * tall))
            make = lambda b: arced(c, 0, r, lo, hi, b)
        elif form == 'ball': r = nm(tall * R.uniform(1.1, 2)); make = lambda b: arced(0, 0, r, lo, hi, b)
        elif form == 'bead': r = nm(tall * R.uniform(1.1, 2)); c = nm(r + size * R.uniform(0.1, 1)); make = lambda b: arced(c, 0, r, lo, hi, b)
        elif form == 'spool': r = nm(tall * R.uniform(1.2, 4)); c = nm(r + size * R.uniform(0.4, 1)); make = lambda b: arced(c, 0, r, lo, hi, b, True)
        elif form == 'cylinder': r = g(0.5, 1.5); make = lambda b: straight(r, r, lo, hi, b)
        else: r0, r1 = g(0.6, 1.5), g(0.6, 1.5); make = lambda b: straight(r0, r1, lo, hi, b)
        solid = make(0); narrow = min(solid.rho(lo + (hi - lo) * j / 200) for j in range(201))
        part = make(nm(narrow * R.uniform(0.1, 0.7))) if R.random() < 0.5 else solid
        r = widest(part); kind = R.choice(('pad', 'pad', 'pocket', 'pocket', 'pocket', 'cut', 'common', 'fuse'))
        up = nm(hi + size * R.uniform(0.05, 0.6)); down = nm(-lo + size * R.uniform(0.05, 0.6)) if R.random() < 0.5 else nm(R.uniform(0.1, 0.8) * -lo)
        L = nm(r * R.uniform(1.1, 3)); w = nm(r * R.uniform(0.15, 0.7) if R.random() < 0.6 else r * R.uniform(1.1, 3)); m = R.choice((0.0, R.uniform(-3, 3), R.uniform(-3, 3), R.uniform(0.9, 1.5) * R.choice((1, -1)), 10 ** R.uniform(-2, 1) * R.choice((1, -1)), R.uniform(1e3, 1e5) * R.choice((1, -1))))
        rim = part.rho(R.choice((lo, hi))); a = R.choice((0, 0, 0, R.uniform(95, 175), -R.uniform(95, 175))); ang = math.radians(a) + math.pi if a > 0 else math.radians(-a)
        if a: L, w = nm(4 * r), nm(4 * r)
        at = lambda off: (rim + off) * math.sin(math.radians(a)) if a else off
        off = nm(m * setting(part, at(0), w, ang, L, up, down)); made, facts = draw(part, kind, at(off), w, ang, L, up, down); facts['off'] = m
        write(folder, '%s-%s%s-%04d' % (form, 'rim' if a else '', kind, i), made, facts)
if __name__ == '__main__':
    out = sys.argv[1]; n = int(sys.argv[2])
    for f in ('chosen', 'heldout'): os.makedirs(os.path.join(out, f), exist_ok=True)
    os.chdir(out); chosen('chosen'); heldout('heldout', n)
    for f, w in WANT.items(): json.dump(w, open('%s-want.json' % f, 'w')); print(f, len(w))
