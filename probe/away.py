# The ordinary designs with the seam away from the features: which are silently wrong, whether the
# warning's check (C) tells, whether its trigger looks at them, and what FreeCAD and the run with no
# fuzzy value make of them. Set 'tool': the tool turned -37.7 degrees, its corners rounded again (57 in
# run 51696739633). Set 'part': the part's sketch on a plane 37.7 degrees round, the tool left alone (119 in run 51715626286).
# Set 'as drawn': the designs as they are (220), for the plain comparison alone.
import collections, glob, json, math, os, random, re, statistics as st, subprocess, time
from concurrent.futures import ThreadPoolExecutor
src = open('probe/tries.py').read().split("def sweep(")[0].replace("print('TRY'", "print('AWY'"); exec(src)
eig = open('probe/eighth.py').read(); exec(eig[eig.index('def parse('):eig.index('def check(')])
fou = open('probe/fourth.py').read(); exec(fou[fou.index('def booleans('):fou.index('def check(')])
N = int(os.environ.get('PROBE_N') or os.cpu_count()); D = '/dev/shm/away/'; os.makedirs(D, exist_ok=True); SMOKE = os.environ.get('SMOKE'); C = collections.Counter
nat = [k for k in ALL if k[0] == 'natural']
if SMOKE: nat = [k for k in nat if re.match(r'(barrel_rib30_left_wide_pocket|barrel_rib150_centred_wide_pocket|barrel_6gon_corners_wide_flat0_pocket|barrel_slot_|cone_half_)', k[1])]
def design(k, by):
    d = json.load(open(ALL[k][0]))
    if by == 'part':
        s = [x for x in d['features'] if x['id'] == 's0000001'][0]; assert s['plane'] == 'xz'; s['plane'] = {'feature': 'w0000001', 'x': '+x', 'reversed': False}
        d['features'].insert(0, {'id': 'w0000001', 'type': 'plane', 'v': 1, 'name': 'Turned', 'method': {'type': 'angle', 'from': 'xz', 'hinge': 'z', 'angle': 37.7}, 'reversed': False})
    elif by == 'tool':
        c, s = math.cos(math.radians(-37.7)), math.sin(math.radians(-37.7)); t = [x for x in d['features'] if x['id'] == 's0000002'][0]; assert t['plane'] == 'xy'
        for p in t['points']: x, y = p['x'], p['y']; p['x'], p['y'] = round(x * c - y * s, 6) + 0.0, round(x * s + y * c, 6) + 0.0
    f = D + by.replace(' ', '') + '-' + k[1] + '.silico'; json.dump(d, open(f, 'w')); return f
def light(k, by):
    f = design(k, by); r = judge(*run(f, f + '.log'), ALL[k][1]); os.remove(f); return k, r
def probed(f, how):
    log = f + '.' + how
    if os.path.exists(log): os.remove(log)
    r = subprocess.run([SILICO, 'check', '--fresh', '--json', f], capture_output=True, text=True, env=dict(os.environ, SILICO_PROBE=how + '=' + log, SILICO_DUMP=f[:-7])); return r.stdout, log
def group(n):
    t = '_'.join(n.split('_')[1:-2]); return re.sub(r'^(rib(?!90)|slant)\d+', r'\1', t) + ' ' + n.split('_')[-2]
def tells(b, floor): return warns(b, floor)
R = random.Random(37); chosen = {}
for by in ('as drawn', 'tool', 'part'):
    with ThreadPoolExecutor(N) as pool: res = dict(pool.map(lambda k: light(k, by), nat))
    silent = sorted(k for k in nat if res[k][0] == 'SILENT'); good = [k for k in nat if res[k][0] in ('right', 'small')]
    say('SET', by, len(nat), dict(C(v[0] for v in res.values())), 'of', dict(C(k[1].split('_')[0] for k in silent)), '%.0f s in' % (time.time() - START)); say('SET FAMILIES', by, C(group(k[1]) for k in silent).most_common(60))
    # A plain comparison: a result whose volume is its base's to within what the boolean's own reach
    # could move (f times the surface), or to some share of the base, though the tool overlaps the
    # part (for a pad: reaches out of it) by hand.
    def moved(k): b, w = res[k][1], ALL[k][1]; d = abs(b['v'] - w['base']); return d, d / (b['fuzzy'] * b['area']), d / w['base']
    ms, mg = {k: moved(k) for k in silent}, {k: moved(k) for k in good}
    say('PLAIN', by, 'silent results that leave the base as it was: within f times the surface', sum(m[1] <= 1 for m in ms.values()), 'of', len(ms), {'%g of the base' % t: sum(m[2] <= t for m in ms.values()) for t in (1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4)}, '| good results it would refuse', sum(m[1] <= 1 for m in mg.values()), 'of', len(mg), {'%g of the base' % t: sum(m[2] <= t for m in mg.values()) for t in (1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4)}, 'the least a good one changes', ['%s %.3g mm3, %.3g of the base, %.3g times f by the surface' % ((k[1],) + (mg[k][0], mg[k][2], mg[k][1])) for k in sorted(mg, key=lambda k: mg[k][2])[:3]])
    if by == 'as drawn': continue
    picks = silent + R.sample(good, min(len(good), 40 if SMOKE else max(1500, len(silent)))); rows = {}
    def one(k):
        f = design(k, by); out, log = probed(f, 'built'); m = parse(log); os.remove(log); done = [x['DONE'] for x in m.values() if 'DONE' in x]
        _, log = probed(f, 'check'); bs = booleans(log); os.path.exists(log) and os.remove(log)
        if k not in ms: [os.remove(x) for x in glob.glob(glob.escape(f[:-7]) + '*')]
        return k, (done[-1] if done else None, bs[-1] if bs else None, m)
    with ThreadPoolExecutor(N) as pool: rows = dict(pool.map(one, picks))
    say('SECOND RUN', by, dict(sum((ends(v[2]) for v in rows.values()), C())), 'no answer', sum(not v[0] or not v[1] for v in rows.values()))
    rows = {k: v for k, v in rows.items() if v[0] and v[1]}; S = [k for k in silent if k in rows]; G = [k for k in rows if k not in ms]
    near = lambda k: rows[k][1]['nearest'] <= 3 * (rows[k][0]['fuzzy'] + 2e-7)
    TRIGGERS = {'every boolean': lambda k: True, 'a rounded turned wall': lambda k: rows[k][0]['general'] > 0, 'one with a seam': lambda k: rows[k][0]['seamed'] > 0, 'a new corner near a seam': near, 'both': lambda k: near(k) and rows[k][0]['general'] > 0}
    for t, looks in TRIGGERS.items():
        a = [k for k in S if looks(k)]; b = [k for k in G if looks(k)]; every = a + b
        cost = [(rows[k][0]['again_us'] + rows[k][0]['volumes_us'] + rows[k][0]['points_us']) / rows[k][0]['first_us'] for k in every]
        say('C', by, 'looking at', t, '| looks at', len(a), 'of', len(S), 'silent and', len(b), 'of', len(G), 'good |', {fl: 'tells of %d, flags %d good' % (sum(tells(rows[k][0], fl) for k in a), sum(tells(rows[k][0], fl) for k in b)) for fl in ('none', 'whole', 'tool')}, '| takes', cost and 'median %.2f, most %.1f times the boolean' % (st.median(cost), max(cost)))
    # The run with no fuzzy value on each silent one: right, or wrong too.
    say('NONE', by, 'right without the fuzzy value', sum(abs(rows[k][0]['v0'] - ALL[k][1]['want']) <= 1e-3 * ALL[k][1]['want'] and rows[k][0]['solids0'] == 1 for k in S), 'of', len(S))
    for k in S: b = rows[k][0]; say('ROW', by, k[1], 'want %.5f base %.5f got %.5f none %.5f solids %d %d nearest a seam %.3g reach %.3g wrong points %d %d of %d changed %.3g of the base, %.3g times f by the surface' % (ALL[k][1]['want'], ALL[k][1]['base'], b['v'], b['v0'], b['solids'], b['solids0'], rows[k][1]['nearest'], b['fuzzy'] + 2e-7, b['wrong'], b['wrong0'], b['asked'], ms[k][2], ms[k][1]), 'C tells' if tells(b, 'whole') else 'C is silent')
    for k in [k for k in G if tells(rows[k][0], 'none')][:12]: b = rows[k][0]; say('ALARM', by, k[1], 'want %.5f got %.5f none %.5f wrong points %d %d' % (ALL[k][1]['want'], b['v'], b['v0'], b['wrong'], b['wrong0']))
    chosen[by] = S
# FreeCAD on the silent ones: the design in PartDesign, and Silico's own two shapes at its setting and none.
items = [[by + ' ' + k[1], D + by + '-' + k[1], ALL[k][1]['want'], ALL[k][1]['base']] for by, ks in chosen.items() for k in ks]; fc = {}
def freecad(i):
    part = items[i::N]; f = D + 'fc%d' % i; json.dump(part, open(f, 'w'))
    with open(f + '.out', 'w') as o: subprocess.run(['bash', 'probe/fc.sh', 'probe/fcaway.py'], stdout=o, stderr=subprocess.STDOUT, env=dict(os.environ, FCA=f), timeout=1500)
    return [json.loads(l[4:]) for l in open(f + '.out', errors='replace') if l.startswith('FCA ')], open(f + '.out', errors='replace').read()[-300:]
if items:
    with ThreadPoolExecutor(N) as pool:
        for got, end in pool.map(freecad, range(min(N, len(items)))):
            for d in got: fc[d['name']] = d
            if not got: say('FREECAD SAID NOTHING', end)
def freecads(z, want, base):
    if not z: return 'no answer'
    if abs(z[0] - want) <= 1e-3 * want: return 'right' if z[1] == 1 else 'right in pieces'
    return 'the base as it was' if abs(z[0] - base) <= 1e-5 * base else 'wrong, one solid' if z[1] == 1 else 'wrong, several solids'
for by in chosen:
    mine = [x for x in items if x[0].startswith(by + ' ')]
    say('FREECAD', by, 'of', len(mine), {w: dict(C(freecads(fc.get(x[0], {}).get(w), x[2], x[3]) for x in mine)) for w in ('design', 'shapes', 'shapes with none', 'overlap')}, 'drawn alike', dict(C(str(fc.get(x[0], {}).get('alike')) for x in mine)), 'raised', [fc[x[0]]['raised'] for x in mine if fc.get(x[0], {}).get('raised')][:3])
    for x in mine: d = fc.get(x[0], {}); say('FCROW', x[0], 'want %.5f base %.5f' % (x[2], x[3]), {w: d.get(w) and ['%.5f' % d[w][0], d[w][1]] for w in ('design', 'shapes', 'shapes with none', 'overlap')})
# What looking at each kind of wall costs in the repository's own documents.
tot = collections.defaultdict(lambda: [0, 0.0, 0.0])
for f in sorted(glob.glob('tests/oracle/*.silico') + glob.glob('tests/golden/*.silico')):
    log = D + 'repo'; os.path.exists(log) and os.remove(log)
    subprocess.run([SILICO, 'check', '--fresh', '--json', f], capture_output=True, env=dict(os.environ, SILICO_PROBE='built=' + log))
    for x in parse(log).values():
        b = x.get('DONE')
        if not b: tot['not finished'][0] += 1; continue
        for t, yes in (('every boolean', True), ('a rounded turned wall', b['general'] > 0), ('one with a seam', b['seamed'] > 0)):
            if yes: tot[t][0] += 1; tot[t][1] += b['first_us'] / 1000; tot[t][2] += (b['again_us'] + b['volumes_us'] + b['points_us']) / 1000
say('REPO', {t: '%d booleans taking %.0f ms, the check %.0f ms more' % tuple(v) for t, v in tot.items()})
assert not SMOKE or (chosen.get('part') and any(d.get('design') and d.get('shapes') for d in fc.values())), 'nothing silent, or no answer from FreeCAD'
say('AWAYDONE')
