# Silico refuses a feature that changes nothing, by a line of a billionth of the part's volume. Three
# other lines, fixed in writing before this ran (/tmp/occt-seam-evidence.md, "The refusal's line"),
# counted on designs never drawn before: real shallow features on purpose, new turned parts, and
# square features at many angles. Then which of the ordinary designs Silico refuses are right in FreeCAD.
import collections, glob, json, math, os, random, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from fractions import Fraction as Q
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import draw, natural
from draw import PARTS, Sketch, arced, straight, filleted, widest, nm
SILICO = 'target/release/silico'; N = int(os.environ.get('PROBE_N') or os.cpu_count()); D = '/dev/shm/nothing/'; os.makedirs(D, exist_ok=True); SMOKE = bool(os.environ.get('SMOKE')); C = collections.Counter; START = time.time()
def say(*a): print('NTH', *a, flush=True)
def light(path):
    log = path + '.log'; os.path.exists(log) and os.remove(log)
    r = subprocess.run([SILICO, 'check', '--fresh', '--json', path], capture_output=True, text=True, env=dict(os.environ, SILICO_PROBE='light=' + log)); out = []
    if os.path.exists(log):
        for l in open(log): t = l.split(); out.append({t[i]: float(t[i + 1]) for i in range(1, len(t) - 1, 2)})
        os.remove(log)
    codes = set(re.findall(r'"code": ?"([a-z_]+)"', r.stdout)) - {'fingerprint_missing'}; said = ''
    if codes:
        m = re.findall(r'"message": ?"((?:[^"\\]|\\.)*)"', r.stdout); m = [x for x in m if 'fingerprint' not in x]
        said = next((w for w in m if w), '')
    return codes, said, (out[-1] if out else None), r.stdout
def why(said):
    return ('changes nothing' if re.search(r'(adds|removes) nothing', said) else 'in several pieces' if re.search(r'solids', said) else 'nothing left' if 'leaves nothing' in said else 'the boolean failed: ' + re.sub(r'\b[a-z]\d{7}\b|[\d.]+', '#', said)[:90]) if said else ''
def feature(kind, ext, base, sketch='s0000002'): return {"id": "q0000001", "type": kind, "v": 1, "name": "Tool", "base": base, "sketch": sketch, "extent": ext}
def doc(*f): return {"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": list(f)}
def polygon(id, name, pts):
    s = Sketch(id, name, "xy"); ids = [s.p(*p) for p in pts]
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
    return 'shallow-%05d' % i, doc(*base, tool, feature(kind, ext, "p0000001")), float(change), whole, note
# --- New turned parts, with ordinary features on them.
SQUARE = re.compile(r'^(tab|side|quarter|half|halfx|corner|slot|key|keyway|block|rib90)')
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
def ordinary(name, part, tool, raw, kind, z, places, by, angle, whole):
    h = part.hi; up, down = {'through': (1.5 * h, 1.5 * h), 'low': (1.5 * h, h / 7), 'floor': (1.5 * h, h / 7), 'flush': (h, h)}[z]; up, down = nm(up), nm(down); a = math.radians(angle)
    pts = [(round(x, places) + 0.0, round(y, places) + 0.0) for x, y in raw]
    if by == 'tool': pts = turn(pts, -a)
    if len(set(pts)) < len(pts): return None
    first, second = (up, down) if kind == 'pad' else (down, up); profile = json.loads(json.dumps(part.profile)); lead = []
    if by == 'part': profile['plane'] = {"feature": "w0000001", "x": "+x", "reversed": False}; lead = [{"id": "w0000001", "type": "plane", "v": 1, "name": "Turned", "method": {"type": "angle", "from": "xz", "hinge": "z", "angle": angle}, "reversed": False}]
    common = natural.inside(part, pts, -down, up); solid = natural.area(pts) * (up + down); change = solid - common if kind == 'pad' else common
    d = doc(*lead, profile, {"id": "r0000001", "type": "revolve", "v": 1, "name": "Part", "sketch": "s0000001", "axis": "y_axis", "extent": {"type": "one_side", "angle": 360, "reversed": False}}, polygon("s0000002", "Tool profile", pts), feature(kind, {"type": "two_sides", "length": first, "length2": second}, "r0000001"))
    return name, d, change, whole, {'fam': re.split(r'\d*[-]', tool)[0] or tool, 'tool': tool, 'square': bool(SQUARE.match(tool)), 'by': by, 'angle': angle, 'size': 2 * widest(part), 'z': z, 'kind': kind, 'places': places}
def whole_of(part): R = widest(part); return natural.inside(part, [(-9 * R, -9 * R), (9 * R, -9 * R), (9 * R, 9 * R), (-9 * R, 9 * R)], part.lo, part.hi)
KINDS = (('pad', 'through'), ('pad', 'low'), ('pad', 'flush'), ('pocket', 'through'), ('pocket', 'floor'))
# --- One design judged: today's answer, and what each line would say.
def judged(item, hand):
    name, d, change, whole, note = item; f = D + name + '.silico'; json.dump(d, open(f, 'w')); codes, said, b, raw = light(f)
    if codes and not said: said = raw[:200]
    out = {'name': name, 'note': note, 'change': change, 'whole': whole, 'said': why(said) if codes else ''}
    if b is None: out['is'] = 'no boolean'; return out
    up = b['op'] == 1; got = (b['v'] - b['base_v']) * (1 if up else -1); f0 = b['fuzzy']; out.update(got=got, fuzzy=f0, solids=b['solids'], new_area=b['new_area'], new_faces=b['new_faces'], both_faces=b['both_faces'], tool_area=b['tool_area'], v=b['v'], base_v=b['base_v'])
    slack = 2e-9 * whole + hand * whole; told = 0.05 * change + slack
    out['lines'] = [got <= 0.1 * f0 * b['tool_area'], got <= 0.1 * f0 * b['new_area'], b['new_faces'] == 0]
    if codes: out['is'] = 'refused'
    elif change <= slack: out['is'] = 'nothing to do'
    elif got <= 0.1 * change: out['is'] = 'left unchanged'
    elif abs(got - change) <= told: out['is'] = 'right'
    elif abs(got - change) <= 1e-3 * (whole + (change if up else -change)): out['is'] = 'off, by under 0.1% of the part'
    else: out['is'] = 'SILENT'
    return out
LINES = ("the tool's surface", 'the new surface', 'no new face'); keep = []
def words(o):
    n = o['note']; return '%s %s | by hand %.6g got %.6g mm3, part %.6g mm3 across %.6g | in or out by %s, setting %.3g | line 1 %.3g, line 2 %.3g, new faces %d area %.4g' % (o['name'], {k: v for k, v in n.items() if k not in ('size', 'depth')}, o['change'], o['got'], o['whole'], n['size'], n.get('depth', 'mean %.3g' % (o['got'] / o['new_area']) if o['new_area'] else '?'), o['fuzzy'], 0.1 * o['fuzzy'] * o['tool_area'], 0.1 * o['fuzzy'] * o['new_area'], o['new_faces'], o['new_area'])
def report(label, outs, square=False):
    say('SET', label, len(outs), dict(C(o['is'] for o in outs)), '%.0f s in' % (time.time() - START))
    say('REFUSED', label, 'today, though it should change the part', C(o['said'] for o in outs if o['is'] == 'refused' and o['change'] > 2e-9 * o['whole']).most_common(8), '| and truly nothing to do', sum(o['is'] == 'refused' and o['change'] <= 2e-9 * o['whole'] for o in outs))
    left = [o for o in outs if o['is'] == 'left unchanged']; right = [o for o in outs if o['is'] == 'right']; nil = [o for o in outs if o['is'] == 'nothing to do']; off = [o for o in outs if o['is'] in ('SILENT', 'off, by under 0.1% of the part')]
    deep = lambda o: o['note'].get('depth', o['got'] / o['new_area'] if o['new_area'] else 0) > o['fuzzy']
    for i, w in enumerate(LINES):
        bad = [o for o in right if o['lines'][i]]
        say('LINE', label, i + 1, w, '| left unchanged: refuses', sum(o['lines'][i] for o in left), 'of', len(left), '| right: refuses', len(bad), 'of', len(right), 'of them deeper than the setting', sum(deep(o) for o in bad), '| nothing to do and let through today: refuses', sum(o['lines'][i] for o in nil), 'of', len(nil), '| otherwise wrong: refuses', sum(o['lines'][i] for o in off), 'of', len(off))
        for o in sorted(bad, key=lambda o: -(o['got'] / (0.1 * o['fuzzy'] * (o['tool_area'] if i == 0 else o['new_area'] or 1e-300))))[:200 if i else 25]: say('WRONGLY REFUSED line', i + 1, label, words(o))
        for o in [o for o in left if not o['lines'][i]][:200 if i else 25]: say('MISSED line', i + 1, label, words(o))
    # How near the right ones come to line 2, and the left-unchanged ones to it.
    if right: say('NEAREST', label, 'right ones by change over line 2:', [('%.3g' % (o['got'] / (0.1 * o['fuzzy'] * o['new_area'])), o['name']) for o in sorted((o for o in right if o['new_area']), key=lambda o: o['got'] / o['new_area'] / o['fuzzy'])[:6]])
    if left: say('LEFT', label, C((o['note'].get('fam'), int(o['new_faces'])) for o in left).most_common(30))
    for o in off: say('WRONG', label, o['is'], words(o))
    keep.extend(o for o in left + off if True); keep.extend(o for o in right if o['lines'][1] or o['lines'][2]); keep.extend([o for o in right if o['lines'][0]][:40])
def go(label, items, hand):
    with ThreadPoolExecutor(N) as pool: outs = list(pool.map(lambda x: judged(x, hand), [x for x in items if x]))
    report(label, outs); held = {o['name'] for o in keep}
    for o in outs:
        if o['name'] not in held:
            for x in glob.glob(glob.escape(D + o['name']) + '.*'): os.remove(x)
    return outs
R = random.Random(20261225)
outs = go('shallow', [shallow(R, i) for i in range(120 if SMOKE else 9000)], 0)
for fam in sorted({o['note']['fam'] for o in outs}): x = [o for o in outs if o['note']['fam'] == fam]; say('FAMILY', fam, len(x), dict(C(o['is'] for o in x)), 'deeper than the setting', dict(C(o['is'] for o in x if o['note']['depth'] > o.get('fuzzy', 0))))
R = random.Random(20261226); new = {by: [] for by in ('as drawn', 'tool', 'part')}; ANGLES = (7.5, 15, 22.5, 30, 45, 60, 75, 90, 120, 135, 180)
for i in range(2 if SMOKE else 70):
    form, part = new_part(R); whole = whole_of(part); tools = natural.tools(part); sq = [t for t in tools if SQUARE.match(t)]
    for by in new:
        for j in range(4 if SMOKE else 90):
            tool = R.choice(sq) if j % 3 == 0 else R.choice(list(tools)); kind, z = R.choice(KINDS); angle = 0 if by == 'as drawn' else R.choice(ANGLES + (round(R.uniform(0, 360), 1),) * 5)
            new[by].append(ordinary('new-%s-%02d%s-%s-%02d' % (by.replace(' ', ''), i, form, tool, j), part, tool, tools[tool], kind, z, R.choice((3, 4, 6, 6)), by, angle, whole))
for by in new:
    outs = go('new parts, ' + by, new[by], 1e-6); s = [o for o in outs if o['note']['square']]; say('SQUARE', by, len(s), dict(C(o['is'] for o in s))); [say('SQUARE WRONG', by, o['is'], words(o)) for o in s if o['is'] in ('SILENT', 'left unchanged', 'off, by under 0.1% of the part')]
# --- Every square feature on the nine rounded parts, round the part.
old = {k: p for k, p in PARTS.items() if k not in ('ball', 'cylinder', 'cone')}
if SMOKE: old = {'small': old['small']}
for by in ('tool', 'part'):
    items = []
    for k, part in old.items():
        whole = whole_of(part); tools = natural.tools(part)
        for tool, raw in tools.items():
            if not SQUARE.match(tool) and not tool.startswith(('wedge', 'gusset')): continue
            if SMOKE and tool not in ('tab-rim', 'rib90-left-wide'): continue
            for angle in (37.7,) if SMOKE else (37.7, 7.5, 15, 30, 45, 60, 90, 135, 180, 217.3):
                items += [ordinary('sq-%s-%s-%s-%s-%s-%s' % (by, k, tool, kind, z, angle), part, tool, raw, kind, z, 6, by, angle, whole) for kind, z in KINDS]
    outs = go('square and wedges, ' + by, items, 1e-6); bad = [o for o in outs if o['is'] in ('SILENT', 'left unchanged')]
    say('SQUARES ROUND', by, len(outs), dict(C(o['is'] for o in outs)), 'silent by part', dict(C(o['name'].split('-')[2] for o in bad)), 'by angle', dict(C(o['note']['angle'] for o in bad)), 'by kind', dict(C((o['note']['fam'], o['note']['kind'], o['note']['z']) for o in bad)), 'square alone', sum(o['note']['square'] for o in bad), 'of', sum(o['note']['square'] for o in outs))
    for o in bad: say('SQUARE WRONG', by, o['is'], words(o))
# --- FreeCAD on what was kept: every design wrong, left unchanged, or refused by a line though right.
def freecad(items, label):
    fc = {}
    def one(i):
        p = items[i::N]; f = D + 'fc%d' % i; json.dump(p, open(f, 'w'))
        with open(f + '.out', 'w') as o: subprocess.run(['bash', 'probe/fc.sh', 'probe/fcnothing.py'], stdout=o, stderr=subprocess.STDOUT, env=dict(os.environ, FCA=f), timeout=3000)
        t = open(f + '.out', errors='replace').read(); return [json.loads(l[4:]) for l in t.splitlines() if l.startswith('FCN ')], t[-300:]
    if items:
        with ThreadPoolExecutor(N) as pool:
            for got, end in pool.map(one, range(min(N, len(items)))):
                for d in got: fc[d['name']] = d
                if not got: say('FREECAD SAID NOTHING', label, end)
    return fc
keep = {o['name']: o for o in keep}; fc = freecad([[n, D + n] for n in keep], 'kept')
def theirs(o):
    z = fc.get(o['name'], {}).get('got')
    if not z: return 'no answer'
    g = (z['v'] - z['base']) * (1 if o['v'] > o['base_v'] or fc[o['name']]['pad'] else -1); told = 0.05 * o['change'] + 4e-9 * o['whole'] + z['slack']
    return ('left unchanged' if g <= 0.1 * o['change'] else 'right' if abs(g - o['change']) <= told else "Silico's wrong number" if abs(z['v'] - o['v']) <= 1e-3 * o['v'] else 'another wrong number') + ('' if z['solids'] == 1 else ' in %d solids' % z['solids'])
for label, x in (('left unchanged', [o for o in keep.values() if o['is'] == 'left unchanged']), ('silent', [o for o in keep.values() if o['is'] == 'SILENT']), ('right, refused by line 1 (some)', [o for o in keep.values() if o['is'] == 'right' and o['lines'][0]]), ('right, refused by line 2', [o for o in keep.values() if o['is'] == 'right' and o['lines'][1]]), ('right, refused by line 3', [o for o in keep.values() if o['is'] == 'right' and o['lines'][2]]), ('square, wrong or unchanged', [o for o in keep.values() if o['note'].get('square') and o['is'] in ('SILENT', 'left unchanged')])):
    say('FREECAD', label, len(x), dict(C(theirs(o) for o in x)))
    for o in x[:60]: say('FCROW', label, o['name'], theirs(o), 'by hand %.6g Silico %.6g' % (o['change'], o['got']), json.dumps(fc.get(o['name'], {})))
# --- The designs already found silent, by the two new lines; and the ordinary ones Silico refuses.
W = json.load(open('probe/natural-want.json')); known = json.load(open('probe/silent-names.json')); outs = []
def again(x):
    by, n = x; d = json.load(open('probe/natural/%s.silico' % n)); w = W[n]
    if by == 'part':
        s = d['features'][0]; s['plane'] = {'feature': 'w0000001', 'x': '+x', 'reversed': False}; d['features'].insert(0, {'id': 'w0000001', 'type': 'plane', 'v': 1, 'name': 'Turned', 'method': {'type': 'angle', 'from': 'xz', 'hinge': 'z', 'angle': 37.7}, 'reversed': False})
    elif by == 'tool':
        t = [f for f in d['features'] if f['id'] == 's0000002'][0]
        for p, (a, b) in zip(t['points'], turn([(p['x'], p['y']) for p in t['points']], math.radians(-37.7))): p['x'], p['y'] = a, b
    return judged(('known-%s-%s' % (by.replace(' ', ''), n), d, abs(w['want'] - w['base']), w['base'], {'fam': n.split('_')[1], 'size': 0}), 1e-6)
with ThreadPoolExecutor(N) as pool: outs = list(pool.map(again, [(by, n) for by in known for n in (known[by][:6] if SMOKE else known[by])]))
keep = []
for by in known: report('known, ' + by, [o for o in outs if o['name'].startswith('known-%s-' % by.replace(' ', ''))])
names = sorted(W) if not SMOKE else [n for n in sorted(W) if n.startswith(('small_tab', 'cylinder_tab', 'barrel_rib30_left'))]
with ThreadPoolExecutor(N) as pool: outs = list(pool.map(lambda n: again(('as drawn', n)), names))
ref = [o for o in outs if o['is'] in ('refused', 'no boolean')]; say('OLD', len(outs), dict(C(o['is'] for o in outs)), 'refused by reason', C(o['said'] for o in ref).most_common(12))
fc = freecad([[o['name'], D + o['name']] for o in ref], 'refused'); table = C(); rows = collections.defaultdict(list)
for o in ref:
    z = fc.get(o['name'], {}).get('got'); n = o['name'].split('-', 2)[2]; w = W[n]; right = z and abs(z['v'] - w['want']) <= 1e-3 * w['want']
    k = ('truly changes nothing' if o['change'] <= 1e-9 * o['whole'] else 'should change under 0.1%' if o['change'] <= 1e-3 * o['whole'] else 'should change it', o['said'], 'FreeCAD no answer' if not z else 'FreeCAD right, one solid' if right and z['solids'] == 1 else 'FreeCAD right, %s solids' % ('2 or more' if z['solids'] > 1 else 'no') if right else 'FreeCAD wrong'); table[k] += 1; rows[k].append(n)
for k, v in table.most_common(): say('WHY REFUSED', v, k, C(re.sub(r'\d+', '', n.split('_')[1]) + ' ' + n.split('_')[-2] for n in rows[k]).most_common(6), rows[k][:4])
for k in rows:
    if k[2] == 'FreeCAD right, one solid' and k[0] != 'truly changes nothing':
        for n in rows[k][:60]: say('REFUSED ROW', k[0], '|', k[1], '|', n, 'by hand %.6g of %.6g' % (abs(W[n]['want'] - W[n]['base']), W[n]['base']), json.dumps(fc['known-asdrawn-' + n]['got']))
say('NOTHINGDONE')
