# The fresh count: designs never drawn before, and the old ones swept FreeCAD's way, each judged by
# its volume worked by hand, with three things asked of every one side by side: the points, the run
# with no fuzzy value, and what a refusal could go by. Every rule was written down first
# (/tmp/occt-seam-evidence.md, "The refusal's line" and "The checks: the test, written down before its run").
import base64, collections, glob, json, math, os, random, re, statistics as st, subprocess, sys, time, zlib
from concurrent.futures import ThreadPoolExecutor
from fractions import Fraction as Q
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import draw, natural
from draw import PARTS, Sketch, arced, straight, filleted, widest, nm
SILICO = 'target/release/silico'; N = int(os.environ.get('PROBE_N') or os.cpu_count()); D = '/dev/shm/nothing/'; os.makedirs(D, exist_ok=True); SMOKE = bool(os.environ.get('SMOKE')); C = collections.Counter; START = time.time()
def say(*a): print('NTH', *a, flush=True)
# One document through Silico: what it said, and each boolean's numbers. `far` sweeps a two-sided
# feature from its far end, as FreeCAD does; `told` asks the checks too.
DRIFT = []; WARNINGS = set(open('crates/silico-core/tests/contract/warning-codes.txt').read().split())
def run(path, far=True, told=True, fuzzy=True, dump=None):
    log = path + '.log'; os.path.exists(log) and os.remove(log); e = dict(os.environ, SILICO_PROBE=('' if fuzzy else 'none ') + ('told=' if told else 'light=') + log)
    if far: e['SILICO_PROBE_FAR'] = '1'
    if dump: e['SILICO_DUMP'] = dump
    try: text = subprocess.run([SILICO, 'check', '--fresh', '--json', path], capture_output=True, text=True, env=e, timeout=900).stdout
    except subprocess.TimeoutExpired: text = '{"code": "took_too_long", "message": "no answer in 900 s"}'
    bs = []; by = {}
    for l in open(log) if os.path.exists(log) else []:
        t = l.split(); d = {t[i]: float(t[i + 1]) for i in range(1, len(t) - 1, 2)}; k = d['pid'], d['n']
        if t[0] == 'LIGHT': by[k] = dict(d, marks={'LIGHT'}); bs.append(by[k])
        else: by[k].update(d); by[k]['marks'].add(t[0])
    os.path.exists(log) and os.remove(log)
    codes = set(re.findall(r'"code": ?"([a-z_]+)"', text)) - WARNINGS; said = ''
    if 'drift' in codes: codes = codes - {'drift'}; DRIFT.append((os.path.basename(path), re.findall(r'solves to other values than its file holds: [^"]{0,200}', text)[:1]))
    if codes: said = next((x for x in re.findall(r'"message": ?"((?:[^"\\]|\\.)*)"', text) if x and 'fingerprint' not in x and 'solves to other values' not in x), text[:200])
    if told and any(b['general'] and not b['marks'] & {'AGAIN', 'SKIPPED'} for b in bs):
        c2, s2, b2 = run(path, far, False, fuzzy, dump); out = []; left = list(bs); same = lambda a, b: all(a[k] == b[k] for k in ('op', 'v', 'base_v', 'tool_area', 'new_area'))
        for a in b2:  # what the run asked no check gives, with what the asked one had said by then
            b = next((x for x in left if same(a, x)), None)
            if b is None: out.append(dict(a, hung='never reached')); continue
            left.remove(b); out.append(dict(b, hung='the run with no fuzzy value' if 'TOLD' in b['marks'] else 'the points') if b['general'] and not b['marks'] & {'AGAIN', 'SKIPPED'} else b)
        return c2, s2, out
    return codes, said, bs
def why(said):
    return ('changes nothing' if re.search(r'(adds|removes) nothing', said) else 'in several pieces' if re.search(r'solids', said) else 'nothing left' if 'leaves nothing' in said else 'the boolean failed: ' + re.sub(r'\b[a-z]\d{7}\b|[\d.]+', '#', said)[:90]) if said else ''
def feature(kind, ext, base, sketch='s0000002'): return {"id": "q0000001", "type": kind, "v": 1, "name": "Tool", "base": base, "sketch": sketch, "extent": ext}
def doc(*f): return {"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": list(f)}
def polygon(id, name, pts, full=False):
    s = Sketch(id, name, "xy"); ids = [unrounded(s, *p) if full else s.p(*p) for p in pts]
    for a, b in zip(ids, ids[1:] + ids[:1]): s.line(a, b)
    return s.d
def circle(id, name, c, r):
    s = Sketch(id, name, "xy"); s.d['circles'].append({"id": "c0000001", "center": s.p(*c), "radius": nm(r), "construction": False}); return s.d
q = lambda x: Q(round(x * 10**6), 10**6)
def area(p): return sum(a[0] * b[1] - a[1] * b[0] for a, b in zip(p, p[1:] + p[:1])) / 2
def clip(p, w):  # the part of polygon p inside the convex polygon w, exactly
    for a, b in zip(w, w[1:] + w[:1]):
        side = lambda v: (b[0] - a[0]) * (v[1] - a[1]) - (b[1] - a[1]) * (v[0] - a[0]); out = []
        for u, v in zip(p, p[1:] + p[:1]):
            su, sv = side(u), side(v)
            if su >= 0: out.append(u)
            if (su > 0 > sv) or (su < 0 < sv): t = su / (su - sv); out.append((u[0] + t * (v[0] - u[0]), u[1] + t * (v[1] - u[1])))
        p = out
        if not p: return []
    return p
exact = lambda pts: [(q(x), q(y)) for x, y in pts]
turn = lambda pts, a: [(nm(x * math.cos(a) - y * math.sin(a)), nm(x * math.sin(a) + y * math.cos(a))) for x, y in pts]
box = lambda x0, x1, y0, y1: [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
# --- Real shallow features. Each: a document, the change worked by hand, the part's volume, and how
# far the feature goes in or stands out.
def shallow(R, i):
    u = R.uniform; logu = lambda a, b: math.exp(u(math.log(a), math.log(b))); fam = R.choice(('engrave', 'emboss', 'skim', 'coat', 'graze flat cut', 'graze flat pad', 'graze round cut', 'graze round pad', 'hole', 'hole', 'post'))
    kind = 'pad' if fam in ('emboss', 'coat', 'graze flat pad', 'graze round pad', 'post') else 'pocket'; thru = fam == 'hole' and R.random() < 0.6 or fam.startswith('graze') and kind == 'pocket' and R.random() < 0.3
    s = nm(logu(5, 3.4e5 if thru else 6e5)); s2 = nm(s * u(0.3, 1)); t = nm(min(logu(0.5, max(1.0, s)), 4e5)); d = nm(logu(0.001, 0.1)); a = R.choice((0, 0, math.radians(R.choice((15, 30, 45, 60))), math.radians(round(u(0, 180), 1)))); tall = R.random() < 0.4
    high = nm(min(logu(max(0.2, s / 50), s * 1.2), 9e5 - t))
    round_ = fam.startswith('graze round'); r = nm(s / 2)
    if round_: base = [circle("s0000001", "Base", (0, 0), r)]; whole = math.pi * r * r * t
    else: B = turn(box(0, s, 0, s2), a); base = [polygon("s0000001", "Base", B)]; Bx = exact(B); whole = float(area(Bx) * q(t))
    base.append({"id": "p0000001", "type": "pad", "v": 1, "name": "Base pad", "sketch": "s0000001", "extent": {"type": "one_side", "length": t, "reversed": True}})
    note = {'fam': fam, 'size': s, 'thick': t, 'depth': d, 'tall': tall, 'thru': thru, 'angle': round(math.degrees(a), 1)}
    if fam in ('engrave', 'emboss', 'skim', 'coat'):
        if fam in ('skim', 'coat'): m = R.choice((0, 0, s * 0.1)); T = box(-m, s + m, -m, s2 + m) if fam == 'skim' else R.choice((box(0, s, 0, s2), box(0, s, 0, s2 * 0.5), box(s * 0.1, s * 0.9, s2 * 0.1, s2 * 0.9)))
        else:
            w, l = min(logu(0.2, 50), s2 * 0.4), min(logu(0.2, 200), s * 0.4); x, y = u(w, s - w - l), u(w, max(w * 1.01, s2 - 2 * w)); n = R.choice((4, 4, 3, 6))
            T = box(x, x + l, y, y + w) if n == 4 else [(x + w / 2 + w / 2 * math.cos(2 * math.pi * j / n), y + w / 2 + w / 2 * math.sin(2 * math.pi * j / n)) for j in range(n)]
        T = turn(T, a); Tx = exact(T); over = area(clip(Tx, Bx)) if clip(Tx, Bx) else Q(0)
        if kind == 'pocket': change = over * q(d); ext = {"type": "two_sides", "length": d, "length2": high} if tall else {"type": "one_side", "length": d, "reversed": False}
        else: down = nm(min(high, t * 0.5)); ext = {"type": "two_sides", "length": d, "length2": down} if tall else {"type": "one_side", "length": d, "reversed": False}; change = area(Tx) * q(d) + ((area(Tx) - over) * q(down) if tall else 0)
        tool = polygon("s0000002", "Tool", T); note['across'] = round(math.sqrt(float(area(Tx))), 4)
    elif fam.startswith('graze flat'):
        w = nm(max(0.2, s * u(0.02, 0.5))); lo, hi = sorted((u(-0.1, 1.1) * s2, u(-0.1, 1.1) * s2)); lo, hi = (lo, hi) if hi - lo > 0.2 and hi > 0.1 * s2 and lo < 0.9 * s2 else (0.2 * s2, 0.6 * s2)
        if kind == 'pocket': T = turn(box(s - d, s + w, lo, hi), a); over = area(clip(exact(T), Bx)); change = over * q(t); ext = {"type": "through_all", "reversed": False} if thru else {"type": "two_sides", "length": nm(t * 1.5 + 1), "length2": nm(t * 0.5 + 1)}
        else:
            T = turn(box(s - w, s + d, max(lo, 0.05 * s2), min(hi, 0.95 * s2)), a); h = t if R.random() < 0.5 else nm(t * u(0.2, 0.8)); over = area(clip(exact(T), Bx)); change = (area(exact(T)) - over) * q(h); ext = {"type": "one_side", "length": h, "reversed": True}
        tool = polygon("s0000002", "Tool", T); note['across'] = round(hi - lo, 4)
    elif round_:
        if kind == 'pocket': T = turn(box(r - d, r * 1.5, -r, r), a); near = min(abs(x1 * y2 - x2 * y1) / math.hypot(x2 - x1, y2 - y1) for (x1, y1), (x2, y2) in [(T[3], T[0])]); change = draw.seg(r, near) * t; ext = {"type": "through_all", "reversed": False} if thru else {"type": "two_sides", "length": nm(t * 1.5 + 1), "length2": nm(t * 0.5 + 1)}; note['across'] = round(2 * math.sqrt(max(r * r - near * near, 0)), 4)
        else:
            w = nm(min(logu(0.2, 50), r * 0.5)); T = turn(box(0, r + d, -w, w), a); h = t if R.random() < 0.5 else nm(t * u(0.2, 0.8)); change = (2 * w * (r + d) - (w * math.sqrt(r * r - w * w) + r * r * math.asin(w / r))) * h; ext = {"type": "one_side", "length": h, "reversed": True}; note['across'] = 2 * w
        tool = polygon("s0000002", "Tool", T)
    else:
        rr = nm(min(logu(0.05, 5), s2 * 0.2)); x, y = turn([(u(0.25, 0.75) * s, u(0.25, 0.75) * s2)], a)[0]; tool = circle("s0000002", "Tool", (x, y), rr); note['across'] = 2 * rr
        if fam == 'hole': deep = t if thru else (d if R.random() < 0.4 else nm(t * u(0.1, 0.9))); ext = {"type": "through_all", "reversed": False} if thru else {"type": "two_sides", "length": deep, "length2": high} if tall else {"type": "one_side", "length": deep, "reversed": False}; change = math.pi * rr * rr * deep; note['depth'] = min(deep, rr)
        else: up = d if R.random() < 0.6 else nm(logu(0.1, 20)); ext = {"type": "two_sides", "length": up, "length2": nm(t * 0.5)} if tall else {"type": "one_side", "length": up, "reversed": False}; change = math.pi * rr * rr * up; note['depth'] = min(up, rr)
    return 'shallow-%05d' % i, doc(*base, tool, feature(kind, ext, "p0000001")), float(change), whole, dict(note, kind=kind)
# --- New turned parts, with ordinary features on them.
SQUARE = re.compile(r'^(tab|side|quarter|half|halfx|corner|slot|key|keyway|block|rib90)(?![a-z0-9])')
def new_part(R):
    g = lambda a, b: round(R.uniform(a, b), R.choice((0, 1, 1, 2)) if b > 3 else 2); form = R.choice(('arc', 'arc', 'arc', 'bead', 'spool', 'fillet', 'fillet', 'cylinder', 'cone', 'ball')); size = R.choice((2, 5, 10, 20, 40, 100)); hi = max(0.5, g(0.3 * size, 1.2 * size)); bore = R.choice((0, 0, 1))
    if form == 'arc':
        r = g(1.3 * hi, 5 * hi); x = math.sqrt(r * r - hi * hi); c = round(size - r, 2)
        if c + x < 0.4 * size: c = round(0.6 * size - x, 2)
        p = lambda b: arced(c, 0, r, -hi, hi, b)
    elif form == 'ball': r = g(1.1 * hi, 2 * hi); p = lambda b: arced(0, 0, r, -hi, hi, b)
    elif form == 'bead': r = g(1.1 * hi, 2 * hi); c = round(r + 0.3 * size, 2); p = lambda b: arced(c, 0, r, -hi, hi, b)
    elif form == 'spool': r = g(1.2 * hi, 4 * hi); c = round(r + 0.6 * size, 2); p = lambda b: arced(c, 0, r, -hi, hi, b, True)
    elif form == 'fillet': f = round(R.uniform(0.05, 0.4) * min(size, hi), 2) or 0.1; p = lambda b: filleted(size, f, -hi, hi, b)
    elif form == 'cylinder': p = lambda b: straight(size, size, -hi, hi, b)
    else: r1 = round(size * R.uniform(0.5, 0.95), 2); p = lambda b: straight(size, r1, -hi, hi, b)
    solid = p(0); narrow = min(solid.rho(-hi + 2 * hi * j / 200) for j in range(201)); return form, p(round(0.3 * narrow, 2)) if bore and narrow > 0.5 else solid
# A corner written in full, as a save writes what the solve gave (a file's coordinates are never rounded).
def unrounded(s, x, y): i = s.p(x, y); s.d['points'][-1].update(x=x + 0.0, y=y + 0.0); return i
# The tool's corners held by dimensions from two lines turned with it.
def held(id, name, raw, theta):
    s = Sketch(id, name, "xy"); d = s.d; c, n = math.cos(math.radians(theta)), math.sin(math.radians(theta)); true = [(x * c - y * n + 0.0, x * n + y * c + 0.0) for x, y in raw]; put = lambda x, y: unrounded(s, x, y); ids = [put(*p) for p in true]
    for a, b in zip(ids, ids[1:] + ids[:1]): s.line(a, b)
    o, u, v = put(0.0, 0.0), put(10 * c, 10 * n), put(-10 * n, 10 * c); s.line(o, u); lu = d['lines'][-1]['id']; s.line(o, v); lv = d['lines'][-1]['id']
    for q in d['points'][-3:] + d['lines'][-2:]: q['construction'] = True
    k = [{"type": "distance_x", "a": "origin", "b": o, "value": 0, "driving": True}, {"type": "distance_y", "a": "origin", "b": o, "value": 0, "driving": True}, {"type": "length", "line": lu, "value": 10, "driving": True},
         {"type": "angle", "a": "x_axis", "b": lu, "value": theta, "driving": True}, {"type": "perpendicular", "a": lu, "b": lv}, {"type": "length", "line": lv, "value": 10, "driving": True}]
    for i, (x, y) in zip(ids, raw):
        for w, line, side in ((x, lv, 'right' if x > 0 else 'left'), (y, lu, 'left' if y > 0 else 'right')): k.append({"type": "on", "point": i, "curve": line} if w == 0 else {"type": "point_line_distance", "point": i, "line": line, "value": abs(w), "side": side, "driving": True})
    d['constraints'] = [dict({"id": "k%07d" % (j + 1)}, **x) for j, x in enumerate(k)]; d['note'] = 'exact ' + json.dumps([[i, x, y] for i, (x, y) in zip(ids, true)]); return d
def turned(angle):
    a = (angle + 180) % 360 - 180; c, n = math.cos(math.radians(a)), math.sin(math.radians(a)); axis = ('+x' if c > 0 else '-x') if abs(c) >= abs(n) - 1e-9 else ('+y' if n > 0 else '-y')
    how = {"type": "angle", "from": "yz", "hinge": "z", "angle": 90} if a == -180 else {"type": "angle", "from": "xz", "hinge": "z", "angle": round(a, 9)}
    return {"id": "w0000001", "type": "plane", "v": 1, "name": "Turned", "method": how, "reversed": False}, {"feature": "w0000001", "x": axis, "reversed": False}
# How a tool's corners were placed. "in full": each where the geometry has it, to the last digits.
# "dimensions to N": a square tool's sides at distances rounded to N decimals, its corners solved in
# full. "corners to N": each corner's own coordinates rounded, as a hand or an agent writes them; Silico
# itself never rounds one (document/sketch.rs, `Coordinate`).
def corner(raw, typed, by, square, angle, places):
    held_ = by.startswith('full') or max(math.dist(a, b) for a, b in zip(raw, typed)) <= 1e-12 * max(1.0, max(math.hypot(*a) for a in raw))
    if by == 'tool' and angle % 90: return 'corners to 6' if held_ or places == 6 else 'corners to %d, then to 6' % places
    return 'in full' if held_ else ('dimensions to %d' if square else 'corners to %d') % places
TWO = (('pad', 'through'), ('pad', 'low'), ('pad', 'flush'), ('pocket', 'through'), ('pocket', 'floor')); ONE = (('pad', 'one up'), ('pocket', 'one down'), ('pocket', 'one top'), ('pocket', 'one top all'), ('pad', 'one flush'))
def ordinary(name, part, tool, raw, kind, z, places, by, angle, whole):
    h = part.hi; pts = [(round(x, places) + 0.0, round(y, places) + 0.0) for x, y in raw] if not by.startswith('full') else [(x + 0.0, y + 0.0) for x, y in raw]
    if len(set(pts)) < len(pts): return None
    profile = json.loads(json.dumps(part.profile)); lead = []; plain = pts
    if by in ('part', 'full part') and angle % 360: plane, profile['plane'] = turned(angle); lead = [plane]
    if by == 'exact':
        t = -angle
        while t <= -180: t += 360
        tool_sketch = held("s0000002", "Tool profile", pts, round(t, 6) + 0.0)
    else:
        if by == 'tool' and angle: pts = turn(pts, -math.radians(angle))
        if by == 'full' and angle: c, n = math.cos(math.radians(angle)), -math.sin(math.radians(angle)); pts = [(x * c - y * n + 0.0, x * n + y * c + 0.0) for x, y in pts]
        if len(set(pts)) < len(pts): return None
        tool_sketch = polygon("s0000002", "Tool profile", pts, by.startswith('full'))
    if z.startswith('one'):
        at = {'one top': h, 'one top all': h, 'one flush': -h}.get(z, 0); length = nm({'one up': 1.5 * h, 'one down': 1.5 * h, 'one top': h / 2, 'one flush': 2 * h}.get(z, 3 * h)); za, zb = (at, at + length) if kind == 'pad' else (at - length, at)
        ext = {"type": "through_all", "reversed": False} if z == 'one top all' else {"type": "one_side", "length": length, "reversed": False}
        if at: lead.append({"id": "w0000002", "type": "plane", "v": 1, "name": "End", "method": {"type": "offset", "from": "xy", "distance": nm(at)}, "reversed": False}); tool_sketch['plane'] = {"feature": "w0000002", "x": "+x", "reversed": False}
    else:
        up, down = {'through': (1.5 * h, 1.5 * h), 'low': (1.5 * h, h / 7), 'floor': (1.5 * h, h / 7), 'flush': (h, h)}[z]; up, down = nm(up), nm(down); za, zb = -down, up; first, second = (up, down) if kind == 'pad' else (down, up); ext = {"type": "two_sides", "length": first, "length2": second}
    by_hand = plain if by == 'exact' else pts; common = natural.inside(part, by_hand, za, zb); solid = natural.area(by_hand) * (zb - za); change = solid - common if kind == 'pad' else common
    d = doc(*lead, profile, {"id": "r0000001", "type": "revolve", "v": 1, "name": "Part", "sketch": "s0000001", "axis": "y_axis", "extent": {"type": "one_side", "angle": 360, "reversed": False}}, tool_sketch, feature(kind, ext, "r0000001"))
    return name, d, change, whole, {'fam': re.split(r'\d*[-]', tool)[0] or tool, 'tool': tool, 'square': bool(SQUARE.match(tool)), 'corner': corner(raw, plain, by, bool(SQUARE.match(tool)), angle, places), 'by': by, 'angle': angle, 'size': 2 * widest(part), 'z': z, 'kind': kind, 'places': places, 'surface': 2 * natural.area(by_hand) + (zb - za) * sum(math.dist(a, b) for a, b in zip(by_hand, by_hand[1:] + by_hand[:1])) if z != 'one top all' else 0}
def whole_of(part): R = widest(part); return natural.inside(part, [(-9 * R, -9 * R), (9 * R, -9 * R), (9 * R, 9 * R), (-9 * R, 9 * R)], part.lo, part.hi)
# --- One design judged: today's answer, what each line would say, and what each check would.
CAP = 1e6  # microseconds a check may take before it says nothing
def warns(b):  # the run with no fuzzy value, with its floor of 0.1% of the part
    return 'AGAIN' in b['marks'] and (not b['built'] or abs(b['v'] - b['v0']) > max(1e-3 * max(b['v'], b['v0'], 1e-300), b['slack']) and (b['wrong'] > 0 or b['wrong0'] == 0))
def checks(b): return {'P': 0 < b.get('few_sure', 0) and b['few_first'] <= CAP, 'own': 0 < b.get('own_sure', 0) and b['own_first'] <= CAP, 'C': warns(b), 'raw': b.get('few_raw', 0), 'own_raw': b.get('own_raw', 0), 'few_sure': b.get('few_sure', 0), 'own_sure': b.get('own_sure', 0), 'v0': b.get('v0'), 'general': b['general'], 'hung': b.get('hung', ''),
                         'ms': [round(b.get(k, 0) / 1000, 2) for k in ('first_us', 'ready_us', 'few_us', 'own_us', 'again_us', 'judge_us')], 'where': [b.get('few_' + a, b.get('own_' + a)) for a in 'xyz'], 'own_where': [b.get('own_' + a) for a in 'xyz']}
def judged(item, hand=1e-6, far=True, told=True):
    name, d, change, whole, note = item; f = D + name + ('' if far else '-near') + '.silico'; json.dump(d, open(f, 'w')); codes, said, bs = run(f, far, told)
    out = {'name': name, 'corner': note.get('corner', '-'), 'file': f, 'far': far, 'note': note, 'change': change, 'whole': whole, 'said': why(said) if codes else ''}
    if not bs: out['is'] = 'no boolean'; return out
    b = bs[-1]; up = b['op'] == 1; got = (b['v'] - b['base_v']) * (1 if up else -1); f0 = b['fuzzy']; out.update(got=got, fuzzy=f0, solids=b['solids'], new_area=b['new_area'], new_faces=b['new_faces'], both_faces=b['both_faces'], tool_area=b['tool_area'], area=b['area'], v=b['v'], base_v=b['base_v'], up=up, **checks(b))
    after = max(whole + (change if up else -change), 0.0); slack = 2e-9 * whole + hand * whole; right = min(0.05 * change + slack, max(1e-6 * max(after, whole), 3 * f0 * b['area']) + slack); e = abs(got - change)
    out['lines'] = [got <= 0.1 * f0 * b['tool_area'], got <= 0.1 * f0 * b['new_area'], b['new_faces'] == 0]
    if codes: out['is'] = 'refused'
    elif change <= slack and e <= max(1e-6 * whole, 3 * f0 * b['area']): out['is'] = 'nothing to do'
    elif change > slack and abs(got) <= 0.1 * change: out['is'] = 'left unchanged'
    elif e <= right: out['is'] = 'right'
    elif e <= 1e-3 * after: out['is'] = 'off, by under 0.1% of the part'
    else: out['is'] = 'SILENT'
    out['made right'] = codes and e <= right and change > 0 and b['new_faces'] > 0
    return out
LINES = ("the tool's surface", 'the new surface', 'no new face'); SAID = ('SILENT', 'left unchanged', 'off, by under 0.1% of the part')
def words(o):
    n = o['note']; return '%s %s | by hand %.6g got %.6g mm3 of a part of %.6g across %.6g, off by %.3g | in or out by %s, setting %.3g | line 1 %.3g, line 2 %.3g, new faces %d area %.4g | points %d of them sure %d, the result\'s own %d sure %d, no fuzzy value %s %s' % (o['name'], {k: v for k, v in n.items() if k not in ('size', 'depth', 'surface')}, o['change'], o['got'], o['whole'], n.get('size', 0), abs(o['got'] - o['change']), n.get('depth', 'mean %.3g' % (o['got'] / o['new_area']) if o['new_area'] else '?'), o['fuzzy'], 0.1 * o['fuzzy'] * o['tool_area'], 0.1 * o['fuzzy'] * o['new_area'], o['new_faces'], o['new_area'], o['raw'], o['few_sure'], o['own_raw'], o['own_sure'], '%.6g' % o['v0'] if o['v0'] is not None else '-', 'TELLS' if o['C'] else '')
# One table: of the wrong ones and the good, which are told by the points alone, the run with no
# fuzzy value alone, both, or neither, and by the refusal's witness.
def tells(label, outs, short=False):
    for v in (SAID[:2] if short else SAID + ('right', 'nothing to do', 'refused')):
        x = [o for o in outs if o['is'] == v and 'P' in o]
        if not x: continue
        neither = [o for o in x if not o['P'] and not o['C']]
        say('TELLS', label, '|', v, len(x), '| on a rounded turned wall', sum(o['general'] > 0 for o in x), '| points alone', sum(o['P'] and not o['C'] for o in x), 'rerun alone', sum(o['C'] and not o['P'] for o in x), 'both', sum(o['P'] and o['C'] for o in x), 'neither', len(neither), '| no new face', sum(o['lines'][2] for o in x), 'of the neither', sum(o['lines'][2] for o in neither), "| the result's own points", sum(o['own'] for o in x), 'of the neither', sum(o['own'] for o in neither), '| none of the four', sum(not o['own'] and not o['lines'][2] for o in neither), '| by the classifier alone', sum(o['raw'] > 0 for o in x), 'and', sum(o['own_raw'] > 0 for o in x))
def times(label, outs):
    x = [o for o in outs if o.get('general') and not o['hung']]
    for w, f in (('the points', lambda o: o['ms'][1] + o['ms'][2]), ("the result's own points", lambda o: o['ms'][3]), ('the run with no fuzzy value', lambda o: o['ms'][4] + o['ms'][5])):
        if x: s = sorted(x, key=f); m = [f(o) for o in s]; say('TIME', label, w, len(x), 'booleans, ms: median %.1f, 9 in 10 under %.1f, 99 in 100 under %.1f, most %.0f' % (m[len(m) // 2], m[len(m) * 9 // 10], m[len(m) * 99 // 100], m[-1]), 'over 1 s', sum(a > CAP / 1000 for a in m), '| the booleans, median %.1f most %.0f' % (st.median(o['ms'][0] for o in x), max(o['ms'][0] for o in x)), '| the slowest', [(o['name'], round(f(o)), round(o['ms'][0])) for o in s[-3:]])
    h = [o for o in outs if o.get('hung')]; say('NEVER CAME BACK', label, C(o['hung'] for o in h), [o['name'] for o in h[:20]])
def alarms(label, outs):
    good = [o for o in outs if o['is'] == 'right']; looked = [o for o in good if o['general']]
    for w in ('P', 'own', 'C'):
        bad = [o for o in good if o[w]]; close = [o for o in bad if abs(o['got'] - o['change']) <= 1e-6 * o['whole']]
        say('FALSE ALARMS', label, {'P': 'the points', 'own': "the result's own points", 'C': 'the run with no fuzzy value'}[w], len(bad), 'of', len(good), 'good, on a rounded turned wall', len(looked), 'one in', round(len(looked) / len(bad)) if bad else 'none', '| of them right to a millionth of the part', len(close))
        for o in bad[:60]: say('FALSE ALARM', w, label, words(o), 'at', o['own_where' if w == 'own' else 'where'])
def rows(label, outs):
    k = ('name', 'corner', 'is', 'said', 'change', 'whole', 'got', 'fuzzy', 'solids', 'new_faces', 'both_faces', 'new_area', 'tool_area', 'area', 'general', 'raw', 'few_sure', 'own_raw', 'own_sure', 'P', 'own', 'C', 'v0', 'hung', 'ms'); t = base64.b64encode(zlib.compress(json.dumps([k] + [[o.get(a) for a in k] for o in outs]).encode(), 9)).decode()
    for i in range(0, len(t), 15000): print('ROWS', label.replace(' ', '_'), i // 15000, t[i:i + 15000], flush=True)
def report(label, outs):
    say('SET', label, len(outs), dict(C(o['is'] for o in outs)), '%.0f s in' % (time.time() - START))
    say('REFUSED', label, 'though it should change the part', C(o['said'] for o in outs if o['is'] == 'refused' and o['change'] > 2e-9 * o['whole']).most_common(8), '| and truly nothing to do', sum(o['is'] == 'refused' and o['change'] <= 2e-9 * o['whole'] for o in outs), '| refused though made right', C(o['said'] for o in outs if o['is'] == 'refused' and o.get('made right')).most_common(4), '| no boolean', C(o['said'] for o in outs if o['is'] == 'no boolean').most_common(3))
    outs = [o for o in outs if 'P' in o]; left = [o for o in outs if o['is'] == 'left unchanged']; right = [o for o in outs if o['is'] == 'right']; nil = [o for o in outs if o['is'] == 'nothing to do']; off = [o for o in outs if o['is'] in ('SILENT', SAID[2])]
    deep = lambda o: o['note'].get('depth', o['got'] / o['new_area'] if o['new_area'] else 0) > o['fuzzy']
    for i, w in enumerate(LINES):
        bad = [o for o in right if o['lines'][i]]
        say('LINE', label, i + 1, w, '| left unchanged: refuses', sum(o['lines'][i] for o in left), 'of', len(left), '| right: refuses', len(bad), 'of', len(right), 'of them deeper than the setting', sum(deep(o) for o in bad), '| nothing to do and let through today: refuses', sum(o['lines'][i] for o in nil), 'of', len(nil), '| otherwise wrong: refuses', sum(o['lines'][i] for o in off), 'of', len(off))
        for o in sorted(bad, key=lambda o: -(o['got'] / (0.1 * o['fuzzy'] * (o['tool_area'] if i == 0 else o['new_area'] or 1e-300))))[:200 if i else 25]: say('WRONGLY REFUSED line', i + 1, label, words(o))
        for o in [o for o in left if not o['lines'][i]][:200 if i else 25]: say('MISSED line', i + 1, label, words(o))
    if right: say('NEAREST', label, 'right ones by change over line 2:', [('%.3g' % (o['got'] / (0.1 * o['fuzzy'] * o['new_area'])), o['name']) for o in sorted((o for o in right if o['new_area']), key=lambda o: o['got'] / o['new_area'] / o['fuzzy'])[:6]])
    if left: say('LEFT', label, C((o['note'].get('fam'), int(o['new_faces'])) for o in left).most_common(30))
    tells(label, outs); hows = sorted({o['corner'] for o in outs}); [tells(label + ' | corners: ' + c, [o for o in outs if o['corner'] == c]) for c in hows if len(hows) > 1]; alarms(label, outs); times(label, outs)
    for o in off + left: say('WRONG', label, o['is'], words(o))
    for o in [o for o in outs if o['is'] == 'refused' and o.get('made right') and o['said'] == 'changes nothing'][:40]: say('REFUSED THOUGH MADE RIGHT', label, words(o))
    if DRIFT: say('DRIFT', label, len(DRIFT), DRIFT[:3]); DRIFT.clear()
# How often a design goes wrong, by how its corners were placed; the ones meant to change nothing left out.
EVERY = []
def columns(label, outs, given=None):
    x = given or [(label, o['corner'], o['note'].get('square', False), o['is'], o['change'] > 1.002e-6 * o['whole'], o.get('P', False), o.get('C', False)) for o in outs]
    for square in (True, False):
        for c in sorted({a[1] for a in x if a[2] == square}):
            y = [a for a in x if a[1] == c and a[2] == square and a[4]]; bad = [a for a in y if a[3] in SAID]
            if y: say('COLUMNS', label, '|', 'square features' if square else 'the others', '| corners', c, '|', len(y), 'right', sum(a[3] == 'right' for a in y), 'silently wrong', len(bad), '(%.2f%%)' % (100 * len(bad) / len(y)), 'refused', sum(a[3] in ('refused', 'no boolean') for a in y), '| of the wrong: points tell', sum(a[5] for a in bad), 'C', sum(a[6] for a in bad), 'neither', sum(not a[5] and not a[6] for a in bad))
def tidy(outs, keep=()):
    for o in outs:
        if o['name'] not in keep and os.path.exists(o['file']): os.remove(o['file'])
def go(label, items, hand=1e-6, far=True, told=True, quiet=False):
    with ThreadPoolExecutor(N) as pool: outs = list(pool.map(lambda x: judged(x, hand, far, told), [x for x in items if x]))
    rows(label, outs); columns(label, outs); EVERY.extend((label, o['corner'], o['note'].get('square', False), o['is'], o['change'] > 1.002e-6 * o['whole'], o.get('P', False), o.get('C', False)) for o in outs) if far and not label.startswith('known') else None
    if not quiet: report(label, outs)
    return outs
# --- FreeCAD on a list of results: its own answer to the same document. A batch that loses one is asked for it again.
def freecad(outs, label, script='probe/fcnothing.py', mark='FCN '):
    fc = {}; end = ''; todo = {o['name']: o for o in outs}
    def one(job):
        i, p = job; f = D + 'fc-%s-%d' % (mark.strip(), i); json.dump([[o['name'], o['file'][:-7]] for o in p], open(f, 'w'))
        with open(f + '.out', 'w') as w:
            try: subprocess.run(['bash', 'probe/fc.sh', script], stdout=w, stderr=subprocess.STDOUT, env=dict(os.environ, FCA=f), timeout=3000)
            except subprocess.TimeoutExpired: pass
        t = open(f + '.out', errors='replace').read(); out = []
        for l in t.splitlines():
            if mark in l:
                try: out.append(json.loads(l[l.index(mark) + len(mark):]))
                except ValueError: pass
        return out, t[-300:]
    for turn_ in range(4):
        left = [o for n, o in todo.items() if n not in fc]
        if not left: break
        k = min(N, len(left)) if turn_ < 2 else len(left)
        with ThreadPoolExecutor(N) as pool:
            for got, end in pool.map(one, [(i, left[i::k]) for i in range(k)]): fc.update({d['name']: d for d in got})
    say('FREECAD ANSWERED', label, len(fc), 'of', len(todo), 'without one', [n for n in todo if n not in fc][:20], end if len(fc) < len(todo) else '', '%.0f s in' % (time.time() - START)); return fc
def theirs(o, fc):
    z = fc.get(o['name'], {}).get('got')
    if not z: return 'no answer'
    g = (z['v'] - z['base']) * (1 if fc[o['name']]['pad'] else -1); told = 0.05 * o['change'] + 4e-9 * o['whole'] + z['slack']; s = ('' if z['solids'] == 1 else ' in %d solids' % z['solids']) + ('' if z['valid'] else ', an invalid shape'); e = abs(g - o['change']); near = 2e-5 * (o['whole'] + (o['change'] if fc[o['name']]['pad'] else 0)) + z['slack']  # FreeCAD measures a volume more coarsely
    if o['change'] <= 2e-9 * o['whole']: return ('unchanged, as it should be' if abs(g) <= told + 1e-6 * o['whole'] else 'changed, though nothing should') + s
    return ('left unchanged' if abs(g) <= 0.1 * o['change'] else 'right' if e <= min(told, near) else "Silico's wrong number" if 'v' in o and abs(z['v'] - o['v']) <= 1e-3 * o['v'] else 'another wrong number') + s
def wrong_in_freecad(label, outs):
    x = [o for o in outs if 'P' in o and (o['is'] in SAID or o['is'] == 'right' and o['lines'][2])][:1500]
    if not x: return
    fc = freecad(x, label)
    for v in SAID + ('right',):
        y = [o for o in x if o['is'] == v]
        if y: say('FREECAD', label, 'Silico ' + v, len(y), dict(C(theirs(o, fc) for o in y)))
    for o in x[:150]: say('FCROW', label, o['is'], o['name'], theirs(o, fc), 'by hand %.6g Silico %.6g' % (o['change'], o['got']), json.dumps(fc.get(o['name'], {})))
# --- What both checks miss: how much wrong material, and how thick at its thickest.
def thin(label, outs):
    x = [o for o in outs if o['is'] in SAID[:2] and not o['P'] and not o['C']][:6 if SMOKE else 72]; say('BOTH MISS', label, len(x))
    if not x: return
    def again(o): run(o['file'], o['far'], False, dump=o['file'][:-7])
    with ThreadPoolExecutor(N) as pool: list(pool.map(again, x))
    got = freecad(x, label + ', how thin', 'probe/fcthin.py', 'FCT ')
    for o in x: say('THIN', label, o['is'], o['name'], 'off by %.4g mm3, %.3g of the part' % (abs(o['got'] - o['change']), abs(o['got'] - o['change']) / o['whole']), 'setting %.3g' % o['fuzzy'], 'no new face' if o['lines'][2] else '', "the result's own points tell" if o['own'] else '', json.dumps(got.get(o['name'], {})))
    for o in x:
        for e in ('base', 'tool', 'result'): p = o['file'][:-7] + '-%s.bin' % e; os.path.exists(p) and os.remove(p)
def finish(label, outs): wrong_in_freecad(label, outs); thin(label, outs); tidy(outs)
# --- 1. The ordinary designs as drawn, as Silico sweeps now and FreeCAD's way, by name.
W = json.load(open('probe/natural-want.json')); KNOWN = json.load(open('probe/silent-names.json'))
RAW = {(k, t.replace('-', '_')): r for k, x in PARTS.items() for t, r in natural.tools(x).items()}
def placed(n, d, by, angle):
    z = n.split('_'); t = '_'.join(z[1:-2]); sk = [f for f in d['features'] if f['id'] == 's0000002'][0]; return corner(RAW[z[0], t], [(p['x'], p['y']) for p in sk['points']], by, bool(SQUARE.match(t.replace('_', '-'))), angle, int(n.rsplit('-', 1)[1]))
def old(by, n):
    d = json.load(open('probe/natural/%s.silico' % n)); w = W[n]; t = '-'.join(n.split('_')[1:-2]); how = placed(n, d, by, 0 if by == 'as drawn' else 37.7)
    if by == 'part':
        s = d['features'][0]; s['plane'] = {'feature': 'w0000001', 'x': '+x', 'reversed': False}; d['features'].insert(0, {'id': 'w0000001', 'type': 'plane', 'v': 1, 'name': 'Turned', 'method': {'type': 'angle', 'from': 'xz', 'hinge': 'z', 'angle': 37.7}, 'reversed': False})
    elif by == 'tool':
        s = [f for f in d['features'] if f['id'] == 's0000002'][0]
        for p, (a, b) in zip(s['points'], turn([(p['x'], p['y']) for p in s['points']], math.radians(-37.7))): p['x'], p['y'] = a, b
    return ('old-%s-%s' % (by.replace(' ', ''), n), d, abs(w['want'] - w['base']), w['base'], {'fam': n.split('_')[1], 'square': bool(SQUARE.match(t)), 'corner': how, 'by': by, 'angle': 0 if by == 'as drawn' else 37.7, 'z': n.split('_')[-1].split('-')[0], 'kind': n.split('_')[-2]})
DRAWN = {s: json.load(open('probe/drawn/%s-want.json' % s)) for s in ('chosen', 'heldout')}
def close(s, f, far=True):
    n = os.path.basename(f)[:-7]; w = DRAWN[s][n]; w = w if isinstance(w, dict) else {'want': w[0]}; g = D + s + '-' + n + '.silico'; json.dump(json.load(open(f)), open(g, 'w')); codes, said, x = run(g, far); o = {'name': s + '-' + n, 'file': g, 'far': far, 'said': why(said) if codes else '', 'change': 0, 'whole': 1, 'got': 0}
    if not x: o['is'] = 'no boolean'; return o
    b = x[-1]; v = w['want']; m = max(v, 1e-9 * w.get('base', v)); e = abs(b['v'] - v) / m; o.update(checks(b), change=v, got=b['v'], v=b['v'], fuzzy=b['fuzzy'], solids=b['solids'], whole=max(v, 1e-9), lines=[False, False, b['new_faces'] == 0], new_faces=b['new_faces'], both_faces=b['both_faces'], new_area=b['new_area'], tool_area=b['tool_area'], note={'fam': n.rsplit('-', 1)[0]}, up=b['op'] == 1, base_v=b['base_v'])
    o['is'] = 'refused' if codes & {'kernel_failed', 'invalid_result'} else 'right' if e < 1e-6 or e < 1e-3 and abs(b['v'] - v) <= 3 * b['fuzzy'] * b['area'] else SAID[2] if e < 1e-3 else 'SILENT'; return o
def told_of(o): return '%s | right volume %.9g Silico %s in %s solids | %s %s | points: %s wrong, %s sure, %s | C: %s, without the setting %s | no face from the feature: %s (%s new) | the result\'s own points: %s sure' % (o['name'], o['change'] if o['name'].startswith(('chosen', 'heldout')) else o['whole'] + (o['change'] if o.get('up') else -o['change']), '%.9g' % o['v'] if 'v' in o else '-', o.get('solids', 0), o['is'], o['said'], o.get('raw'), o.get('few_sure'), 'TELL' if o.get('P') else 'silent', 'TELLS' if o.get('C') else 'silent', o.get('v0'), 'YES' if o.get('new_faces') == 0 else 'no', o.get('new_faces'), o.get('own_sure'))
names = sorted(W) if not SMOKE else [n for n in sorted(W) if n.startswith(('small_tab', 'cylinder_tab', 'barrel_rib30_left', 'barrel_slant135_out_rim', 'small_rib135_centred', 'roundb_3gon_corners_wide_corner0'))]
near = go('as drawn, as swept now', [old('as drawn', n) for n in names], far=False, told=False, quiet=True); far = go('as drawn', [old('as drawn', n) for n in names])
say('OLD', len(near), 'as swept now', dict(C(o['is'] for o in near)), "FreeCAD's way", dict(C(o['is'] for o in far)), 'both', sorted(C((a['is'], b['is']) for a, b in zip(near, far) if a['is'] != b['is']).items()))
no = lambda o: o['is'] in ('refused', 'no boolean'); ask = [b for a, b in zip(near, far) if no(a) or no(b) or a['change'] <= 2e-9 * a['whole'] or a['is'] in SAID or b['is'] in SAID or a['is'] != b['is']]; fc = freecad(ask, 'as drawn: refused, wrong, or meant to change nothing')
for which, outs in (('as swept now', near), ("FreeCAD's way", far)):
    table = collections.defaultdict(list)
    for o in outs:
        if no(o): table[('truly changes nothing' if o['change'] <= 2e-9 * o['whole'] else 'should change under 0.1% of the part' if o['change'] <= 1e-3 * o['whole'] else 'should change it', o['said'], re.sub(r'\d+ solids', 'several solids', theirs(o, fc)))].append(o['name'][len('old-asdrawn-'):])
    say('WHY REFUSED', which, sum(map(len, table.values())), 'truly changes nothing', sum(len(v) for k, v in table.items() if k[0] == 'truly changes nothing'), 'of', sum(o['change'] <= 2e-9 * o['whole'] for o in outs), "let through though it changes nothing", [o['name'] for o in outs if o['change'] <= 2e-9 * o['whole'] and not no(o)][:20])
    for k, v in sorted(table.items(), key=lambda x: -len(x[1])): say('WHY REFUSED', which, len(v), k, C(n.split('_')[0] for n in v).most_common(6), C(re.sub(r'\d+', '', n.split('_')[1]) + ' ' + n.split('_')[-2] for n in v).most_common(6))
    gap = sorted(n for k, v in table.items() if k[0] != 'truly changes nothing' and k[2] in ('right', 'right, an invalid shape') for n in v); say('THE GAP', which, 'refused by Silico, should change the part, right in one solid in FreeCAD', len(gap), 'of them an invalid shape in FreeCAD', sum(len(v) for k, v in table.items() if k[0] != 'truly changes nothing' and k[2] == 'right, an invalid shape'), gap)
both = dict(zip([o['name'] for o in far], zip(near, far)))
for n in (gap if len(gap) <= 12 else random.Random(5).sample(gap, 12)):
    a, b = both['old-asdrawn-' + n]; c = [run(b['file'], w, False, False) for w in (False, True)]; z = fc['old-asdrawn-' + n]['got']
    say('GAP ROW', n, 'by hand %.6g of %.6g' % (a['change'], a['whole']), '| Silico now', a['said'] or a['is'], a.get('got'), a.get('solids'), "| FreeCAD's way", b['said'] or b['is'], b.get('got'), b.get('solids'), '| no fuzzy value, now and its way', [(sorted(x[0]), x[2] and (x[2][-1]['v'], x[2][-1]['solids'])) for x in c], '| FreeCAD', json.dumps(z))
# Whose part and whose tool make the difference: both programs' own shapes, crossed in FreeCAD's boolean.
G = [both['old-asdrawn-' + n][1] for n in gap]; [run(b['file'], True, False, dump=b['file'][:-7]) for b in G]; crossed = freecad(G, 'the gap, crossed', 'probe/fcgap.py', 'FCG '); tally = collections.defaultdict(C)
for b in G:
    x = crossed.get(b['name'], {})
    for k, v in x.items():
        if k.startswith('part'): right_v = b['whole'] + (b['change'] if '_pad_' in b['name'] else -b['change']); tally[k]['right, one solid' if v[1] == 1 and abs(v[0] - right_v) <= 2e-5 * max(right_v, b['whole']) else 'right, several solids' if abs(v[0] - right_v) <= 2e-5 * max(right_v, b['whole']) else 'wrong or none'] += 1
    say('GAP CROSSED', b['name'][len('old-asdrawn-'):], json.dumps(x))
    for e in ('base', 'tool', 'result'): p = b['file'][:-7] + '-%s.bin' % e; os.path.exists(p) and os.remove(p)
say('GAP CROSSED, ALL', len(G), {k: dict(v) for k, v in tally.items()})
moved = [(a, b) for a, b in zip(near, far) if a['is'] != b['is'] and 'v' in a and 'v' in b and fc.get(b['name'], {}).get('got')]; same = lambda o: abs(fc[o['name']]['got']['v'] - o['v']) <= 1e-3 * max(o['v'], 1e-9)
say('MOVED', len(moved), "FreeCAD's volume to 0.1%: only as swept now", sum(same(a) and not same(b) for a, b in moved), 'only its way', sum(same(b) and not same(a) for a, b in moved), 'both', sum(same(a) and same(b) for a, b in moved), 'neither', sum(not same(a) and not same(b) for a, b in moved)); 
for a, b in moved:
    if b['is'] in SAID[:2] or a['is'] in SAID[:2]: say('MOVED ROW', b['name'][len('old-asdrawn-'):], 'was', a['is'], 'its way', b['is'], '| right volume %.9g' % (b['base_v'] + (b['change'] if b['up'] else -b['change'])), 'as swept now %.9g in %d' % (a['v'], a['solids']), 'its way %.9g in %d' % (b['v'], b['solids']), 'FreeCAD %.9g in %d' % (fc[b['name']]['got']['v'], fc[b['name']]['got']['solids']), "| FreeCAD's own number" if same(b) else '')
tidy(near); finish('as drawn', far)
# The designs the evidence page draws, both ways; and joins that lose most of a part with nothing said.
for far_ in (False, True):
    way = "FreeCAD's way" if far_ else 'as swept now'
    for by, n in (('part', 'barrel_rib150_left_wide_pocket_floor-6'), ('tool', 'small_rib90_left_wide_pad_flush-6')):
        if n in W: o = judged(old(by, n), far=far_); say('BOARD', way, told_of(o)); tidy([o])
    for f in sorted(glob.glob('probe/drawn/chosen/barrel-rimpad135-+0.00f.silico') + glob.glob('probe/drawn/chosen/barrelb-bodycut-*.silico')): o = close('chosen', f, far_); say('BOARD', way, told_of(o)); tidy([o])
def loses(outs): return [o for o in outs if o['is'] == 'SILENT' and o.get('up') and o['change'] - o['got'] > 0.5 * o['base_v']]
for o in sorted(loses(far), key=lambda o: len(o['name']))[:40]: say('JOIN LOSES A PART', told_of(o))
# --- 2. Square features and wedges on the nine rounded parts, at ten angles: the tool turned with its
# corners rounded, turned with them held exactly, and the part turned instead.
parts = {k: p for k, p in PARTS.items() if k not in ('ball', 'cylinder', 'cone')}; parts = {'small': parts['small']} if SMOKE else parts; every = []
for by in ('tool', 'exact', 'part'):
    items = []
    for k, part in parts.items():
        whole = whole_of(part)
        for tool, raw in natural.tools(part).items():
            if not SQUARE.match(tool) and not tool.startswith(('wedge', 'gusset')) or SMOKE and tool not in ('tab-rim', 'rib90-left-wide', 'wedge-wide'): continue
            for angle in (37.7,) if SMOKE else (37.7, 7.5, 15, 30, 45, 60, 90, 135, 180, 217.3): items += [ordinary('sq-%s-%s-%s-%s-%s-%s' % (by, k, tool, kind, z.replace(' ', ''), angle), part, tool, raw, kind, z, 6, by, angle, whole) for kind, z in TWO + ONE[2:]]
    outs = go('squares and wedges, ' + by, items); every += outs; a = [abs(o['tool_area'] / o['note']['surface'] - 1) for o in outs if o['note']['surface'] and 'tool_area' in o]; say('TOOL SURFACE against by hand', by, 'worst %.3g median %.3g' % (max(a), st.median(a)))
    s = [o for o in outs if o['note']['square']]; bad = [o for o in s if o['is'] in SAID[:2]]
    say('SQUARES ROUND', by, len(s), dict(C(o['is'] for o in s)), 'wrong by part', dict(C(o['name'].split('-')[2] for o in bad)), 'by kind', dict(C((o['note']['fam'], o['note']['kind'], o['note']['z']) for o in bad)))
    for angle in sorted({o['note']['angle'] for o in s}): y = [o for o in s if o['note']['angle'] == angle]; say('SQUARES AT', by, angle, len(y), dict(C(o['is'] for o in y))); tells('squares, %s, %s degrees' % (by, angle), y, True)
    tells('squares, ' + by, s); finish('squares and wedges, ' + by, outs)
say('HELD CORNERS', dict(C(o['is'] for o in every if o['note']['by'] == 'exact')), C(o['said'] for o in every if o['note']['by'] == 'exact' and o['said']).most_common(5))
assert sum(o['is'] == 'right' for o in every) >= 10 and sum(o['is'] == 'right' for o in far) >= 10 and any(o['C'] or o['P'] for o in far if 'P' in o) and fc, 'the run found nothing to judge'
# --- 3. The ordinary designs turned, FreeCAD's way; those with one-sided tools; and the ones known silent as swept now.
for by in ('tool', 'part'): outs = go('ordinary, %s turned' % by, [old(by, n) for n in names]); tells('squares among the ordinary, %s turned' % by, [o for o in outs if o['note']['square']]); finish('ordinary, %s turned' % by, outs)
for by, angle in (('full', 0), ('full', 37.7), ('full part', 37.7)):  # added after the smoke run, not registered: the same tools, their corners in full
    items = []
    for k, part in (parts if SMOKE else PARTS).items():
        whole = whole_of(part)
        for tool, raw in natural.tools(part).items():
            if not SMOKE or tool in ('tab-rim', 'rib30-left-rim', 'slant135-out-rim', '6gon-flats-rim-flat0', 'rib90-left-wide'): items += [ordinary('%s-%s-%s-%s-%s-%s' % (by.replace(' ', ''), k, tool, kind, z, angle), part, tool, raw, kind, z, 6, by, angle, whole) for kind, z in TWO]
    outs = go('ordinary, corners in full, %s %s degrees' % (by, angle), items); tells('squares among the ordinary, corners in full, %s %s degrees' % (by, angle), [o for o in outs if o['note']['square']]); finish('ordinary, corners in full, %s %s degrees' % (by, angle), outs)
W1 = json.load(open('probe/natural1-want.json'))
def one_sided(n): w = W1[n]; t = '-'.join(n.split('_')[1:-2]); d = json.load(open('probe/natural1/%s.silico' % n)); return 'one-' + n, d, abs(w['want'] - w['base']), w['base'], {'fam': n.split('_')[1], 'square': bool(SQUARE.match(t)), 'corner': placed(n, d, 'as drawn', 0), 'by': 'as drawn', 'angle': 0, 'z': n.split('_')[-1].split('-')[0], 'kind': n.split('_')[-2]}
outs = go('one-sided, as drawn', [one_sided(n) for n in sorted(W1) if not SMOKE or n.startswith('small_tab')]); tells('squares, one-sided, as drawn', [o for o in outs if o['note']['square']]); finish('one-sided, as drawn', outs)
for by in KNOWN: outs = go('known silent as swept now, ' + by, [old(by, n) for n in (KNOWN[by][:6] if SMOKE else KNOWN[by])], far=False); thin('known silent as swept now, ' + by, outs); tidy(outs)
# --- 4. Fresh designs: real shallow features, and new parts.
R = random.Random(20261225); outs = go('shallow', [shallow(R, i) for i in range(120 if SMOKE else 9000)], 0)
for fam in sorted({o['note']['fam'] for o in outs}): x = [o for o in outs if o['note']['fam'] == fam]; say('FAMILY', fam, len(x), dict(C(o['is'] for o in x)), 'deeper than the setting', dict(C(o['is'] for o in x if o['note']['depth'] > o.get('fuzzy', 0))))
finish('shallow', outs); R = random.Random(20261226); R2 = random.Random(20261227); new = {by: [] for by in ('as drawn', 'tool', 'part', 'exact')}; whole_new = []; ANGLES = (7.5, 15, 22.5, 30, 45, 60, 75, 90, 120, 135, 180)
for i in range(2 if SMOKE else 70):
    form, part = new_part(R); whole = whole_of(part); tools = natural.tools(part); sq = [t for t in tools if SQUARE.match(t)]
    for by in new:
        for j in range(6 if SMOKE else 90):
            tool = R.choice(sq) if j % 3 == 0 else R.choice(list(tools)); kind, z = R.choice(TWO + ONE); angle = 0 if by == 'as drawn' else R.choice(ANGLES + (round(R.uniform(0, 360), 1),) * 5)
            new[by].append(ordinary('new-%s-%02d%s-%s-%02d' % (by.replace(' ', ''), i, form, tool, j), part, tool, tools[tool], kind, z, R.choice((3, 4, 6, 6)), by, angle, whole))
    for j in range(6 if SMOKE else 90):  # added, not registered: the same parts, corners in full
        tool = R2.choice(sq) if j % 3 == 0 else R2.choice(list(tools)); kind, z = R2.choice(TWO + ONE); whole_new.append(ordinary('new-full-%02d%s-%s-%02d' % (i, form, tool, j), part, tool, tools[tool], kind, z, 6, 'full', R2.choice((0,) * 5 + ANGLES + (round(R2.uniform(0, 360), 1),) * 5), whole))
fresh = []
for by in new: outs = go('new parts, ' + by, new[by]); fresh += outs; tells('squares, new parts, ' + by, [o for o in outs if o['note']['square']]); finish('new parts, ' + by, outs)
fresh = [o for o in fresh if 'P' in o]; tells('new parts, all', fresh); alarms('NEW PARTS, ALL', fresh); times('NEW PARTS, ALL', fresh)
outs = go('new parts, corners in full', whole_new); tells('squares, new parts, corners in full', [o for o in outs if o['note']['square']]); finish('new parts, corners in full', outs)
for label, w in (('ORDINARY ONES, ALL', ('as drawn', 'ordinary', 'one-sided')), ('SQUARES AND WEDGES, ALL', ('squares',)), ('NEW PARTS, ALL', ('new parts',)), ('ALL', ('as drawn', 'ordinary', 'one-sided', 'squares', 'new parts'))): x = [a for a in EVERY if a[0].startswith(w)]; x and columns(label, [], x)
# --- 5. The repository's own documents, each agreeing with FreeCAD: no check may tell of one.
files = sorted(glob.glob('tests/oracle/*.silico') + glob.glob('tests/golden/*.silico'))
with ThreadPoolExecutor(N) as pool: docs = list(pool.map(lambda f: (f, run(f)), files))
bs = [(f, i, dict(checks(b), name='%s %d' % (os.path.basename(f), i))) for f, (_, _, x) in docs for i, b in enumerate(x)]; looked = [b for b in bs if b[2]['general']]
say('REPO NOT ASKED', [(b[0], b[1], b[2]['hung']) for b in bs if b[2]['hung']][:60], 'documents that failed', [(os.path.basename(f), sorted(c)) for f, (c, _, _) in docs if c][:40])
say('REPO', len(files), 'documents', len(bs), 'booleans', len(looked), 'on a rounded turned wall', '| the points tell of', [b[:2] for b in bs if b[2]['P']], "| the result's own", [b[:2] for b in bs if b[2]['own']], '| the run with no fuzzy value', [b[:2] for b in bs if b[2]['C']]); times('REPO', [b[2] for b in bs])
# --- 6. The ones placed close on purpose, and the random ones drawn with them.
if not SMOKE:
    for s in ('chosen', 'heldout'):
        with ThreadPoolExecutor(N) as pool: outs = list(pool.map(lambda f: close(s, f), sorted(glob.glob('probe/drawn/%s/*.silico' % s))))
        rows('placed close, ' + s, outs); say('SET', 'placed close, ' + s, len(outs), dict(C(o['is'] for o in outs)), '%.0f s in' % (time.time() - START)); outs = [o for o in outs if 'P' in o]; [say('JOIN LOSES A PART', told_of(o)) for o in loses(outs)[:40]]; tells('placed close, ' + s, outs); alarms('placed close, ' + s, outs); thin('placed close, ' + s, outs); tidy(outs)
say('NOTHINGDONE')
