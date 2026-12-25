import collections, glob, json, os, random, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
src = open('probe/tries.py').read().split("def sweep(")[0].replace("print('TRY'", "print('SEV'"); exec(src)
N = int(os.environ.get('PROBE_N') or os.cpu_count()); ALONE = bool(os.environ.get('PLACED_ONLY')); D = '/dev/shm/seventh/'; os.makedirs(D, exist_ok=True)
def check(k, far, dump=None):
    f, w = ALL[k]; log = OUT + '%s-%s-%s.log' % (k[0], k[1], far)
    if os.path.exists(log): os.remove(log)
    e = dict(os.environ, SILICO_PROBE='light=' + log)
    if far: e['SILICO_PROBE_FAR'] = '1'
    if dump: e['SILICO_DUMP'] = dump
    r = subprocess.run([SILICO, 'check', '--fresh', '--json', f], capture_output=True, text=True, env=e); out = []
    if os.path.exists(log):
        for l in open(log): t = l.split(); out.append({t[i]: float(t[i + 1]) for i in range(1, len(t) - 1, 2)})
        os.remove(log)
    return k, judge(set(re.findall(r'"code": ?"([a-z_]+)"', r.stdout)) - {'fingerprint_missing'}, out, w)
def sweep(keys, far, dumps=False):
    with ThreadPoolExecutor(N) as pool: return dict(pool.map(lambda k: check(k, far, D + k[1] + '-near' if dumps and k[0] == 'natural' else None), keys))
keys = [k for k in ALL if k[0] != 'docs2']
if os.environ.get('SMOKE'): keys = [k for k in keys if k[0] == 'natural' and re.match(r'(ball_rib120_left_wide_pocket_floor|round_6gon_corners_wide_corner0_pad_through|barrel_slant135_out_rim_pad_flush|barrel_slot_|cone_rib30_left_rim_pad_low)', k[1])]
if ALONE: keys = [k for k in keys if k[0] == 'natural']  # the placing trials alone; every count from the far end is then the near one's
near = sweep(keys, False, True); far = near if ALONE else sweep(keys, True)
say('swept', len(keys), '%.0f s in' % (time.time() - START))
def family(n): return '_'.join(n.split('_')[1:-2]) if '_' in n else re.sub(r'-+[-+]?[0-9.]+f?$', '', n)
for name, res in (('as it is', near), ('from the far end', far)): say('KINDS', name, sorted(collections.Counter((k[0], v[0]) for k, v in res.items()).items()))
say('MOVED', sorted(collections.Counter((k[0], near[k][0], far[k][0]) for k in keys if near[k][0] != far[k][0]).items()))
for way in sorted({(near[k][0], far[k][0]) for k in keys if near[k][0] != far[k][0]}):
    xs = [k for k in keys if (near[k][0], far[k][0]) == way]
    say('FAMILIES', way, len(xs), collections.Counter((k[0], k[1].split('_')[0].split('-')[0], family(k[1])) for k in xs).most_common(30))
def slants(res): return collections.Counter((res[k][0] == 'SILENT') for k in keys if k[0] == 'natural' and re.search(r'_slant\d+_(in|out)_rim_', k[1]) and k[1].split('_')[0] not in ('ball', 'cone', 'cylinder'))
say('SLANTS as it is', slants(near), 'from the far end', slants(far))
both = [k for k in keys if near[k][0] == far[k][0] == 'right']; say('SAME', len(both), 'to the last bit', sum(near[k][1]['v'] == far[k][1]['v'] for k in both), 'more pieces', sum(far[k][1]['pieces'] > near[k][1]['pieces'] for k in both), 'fewer', sum(far[k][1]['pieces'] < near[k][1]['pieces'] for k in both))
R = random.Random(11); nat = [k for k in keys if k[0] == 'natural']
def some(xs, n): return R.sample(xs, min(n, len(xs)))
sets = {'silent': [k for k in nat if near[k][0] == 'SILENT'], 'moved': some([k for k in nat if near[k][0] != far[k][0]], 500), 'random': some(nat, 600), 'refused': some([k for k in nat if near[k][0] == 'refused'], 200)}
sets = {a: [] if ALONE else b for a, b in sets.items()}; picked = list(dict.fromkeys(k for v in sets.values() for k in v)); say('PICKED', {a: len(b) for a, b in sets.items()}, len(picked))
def dump(k): check(k, False, D + k[1] + '-near'); check(k, True, D + k[1] + '-far')
with ThreadPoolExecutor(N) as pool: list(pool.map(dump, picked))
# The other extents, on a part two of the designs draw: is each swept as FreeCAD sweeps it?
kinds = []
for like in () if ALONE else ('barrel_slot_pad_through-6', 'barrel_slot_pocket_floor-6'):
    f, w = ALL[('natural', like)]
    for label, e in (('one', {'type': 'one_side', 'length': 12, 'reversed': False}), ('one-reversed', {'type': 'one_side', 'length': 12, 'reversed': True}), ('symmetric', {'type': 'symmetric', 'length': 12}), ('two', {'type': 'two_sides', 'length': 5, 'length2': 7}), ('all', {'type': 'through_all', 'reversed': False}), ('all-reversed', {'type': 'through_all', 'reversed': True})):
        d = json.load(open(f)); kind = d['features'][-1]['type']
        if label.startswith('all') and kind == 'pad': continue
        d['features'][-1]['extent'] = e; n = 'kind-%s-%s' % (kind, label); json.dump(d, open(D + n + '.silico', 'w')); ALL[('kinds', n)] = (D + n + '.silico', w); kinds.append(('kinds', n))
for k in kinds: dump(k)
wide = set(sets['silent']) | set(sets['random'][:150]) | set(sets['moved'][:60])
# FreeCAD on a list of designs, in batches, side by side. A batch that crashes or stops answering
# loses the design it was on, which is said, and goes on from the next.
ENDED = {}; SHOWN = []
def batch(job):
    n, items, limit = job; got = {}; part = {}
    while items:
        f = D + 'list-%s' % n; json.dump([[k[1], os.path.abspath(ALL[k][0]), ALL[k][1]['want'], level] for k, level in items], open(f, 'w')); how = None
        with open(f + '.out', 'w') as o, open(f + '.err', 'w') as e:
            q = subprocess.Popen(['bash', 'probe/fc.sh', 'probe/fc7.py'], stdout=o, stderr=e, env=dict(os.environ, FC7=f), start_new_session=True)
            try: how = 'exit %d' % q.wait(timeout=limit)
            except subprocess.TimeoutExpired: how = 'no answer in %d s' % limit; os.killpg(q.pid, 9); q.wait()
        at = ''; new = 0
        for l in open(f + '.out', errors='replace'):
            if l.startswith('FC7 '):
                try: d = json.loads(l[4:])
                except ValueError: continue
                if d.pop('part', None): part[d['name']] = d
                else: got[d['name']] = d; new += 1
            elif l.startswith('AT '): at = l.strip()
            elif l.startswith('SIG'): SHOWN.append(l.rstrip()[:600])
        left = [x for x in items if x[0][1] not in got]
        if left:
            if left[0][0][1] in part: got[left[0][0][1]] = part[left[0][0][1]]
            ENDED[left[0][0][1]] = (how, at if left[0][0][1] in at else 'its build', open(f + '.err', errors='replace').read()[-200:].replace('\n', ' | ')); left = left[1:]
        items = left
    return got
def freecad(items, size, limit):
    jobs = [('%d-%d' % (size, i), items[i:i + size], limit) for i in range(0, len(items), size)]; rows = {}
    with ThreadPoolExecutor(N) as pool:
        for got in pool.map(batch, jobs): rows.update(got)
    return rows
rows = freecad([(k, 1) for k in kinds] + [(k, 2) for k in picked if k in wide], 8, 900); rows.update(freecad([(k, 1) for k in picked if k not in wide], 25, 900))
print('\n'.join(SHOWN[:400]), flush=True)
for n, d in rows.items():
    if d['raised']: print('RAISED', n, d['raised'], flush=True)
say('FREECAD on the picked', len(rows), 'of', len(picked) + len(kinds), '%.0f s in' % (time.time() - START), 'ended', len(ENDED), dict(list(ENDED.items())[:12]))
for k in kinds: say('KIND', k[1], rows.get(k[1], {}).get('kind'))
WAYS = ['pd', 'pd_far', 'pd_walk', 'pd_walk_far', 'ff', 'ff_model', 'fs', 'fs_copy', 'sf', 'ss', 'ss_frame', 's_far', 's_far_frame', 'f_far', 'ss_none']
LINE = 1e-3  # right is within 0.1%, as Silico's results are judged
right = lambda d, w: d.get(w) and abs(d[w][0] - d['want']) <= LINE * d['want']
fine = lambda d, w: d.get(w) and abs(d[w][0] - d['want']) <= 1e-6 * d['want']
# Two results are the same answer within the same 0.1%: FreeCAD measures a volume by OCCT's default
# integration, up to 1e-4 off on these parts' curved faces (docs/ports/measure.md), Silico to 1e-9, so
# a millionth calls one answer two. Every pair between a millionth and 1% is listed, to show the gap.
same = lambda a, b: bool(a and b and abs(a[0] - b[0]) <= LINE * max(abs(a[0]), 1e-9))
def apart(label, pairs):
    v = sorted((abs(a - b) / max(abs(b), 1e-9), n, a, b) for n, a, b in pairs); v = [x for x in v if 1e-6 < x[0] <= 1e-2]
    say('APART', label, len(pairs), 'pairs, past a millionth and within 0.1%', sum(x[0] <= LINE for x in v), 'from 0.1% to 1%', sum(x[0] > LINE for x in v), 'the farthest within', [('%.3g' % x[0],) + x[1:] for x in v if x[0] <= LINE][-6:], 'the nearest beyond', [('%.3g' % x[0],) + x[1:] for x in v if x[0] > LINE][:6])
for s, ks in sets.items():
    ds = [rows[k[1]] for k in ks if k[1] in rows]; say('RIGHT', s, len(ds), {w: sum(bool(right(d, w)) for d in ds) for w in WAYS})
    say('RIGHT to a millionth', s, {w: sum(bool(fine(d, w)) for d in ds) for w in WAYS}); say('RIGHT in several solids', s, {w: sum(bool(right(d, w)) and d[w][1] > 1 for d in ds) for w in WAYS}); say('FREECAD', s, 'right', sum(bool(right(d, 'pd')) for d in ds), 'as Silico', sum(bool(not right(d, 'pd') and same(d.get('pd'), d.get('ss'))) for d in ds), 'wrong by another', sum(bool(d.get('pd') and not right(d, 'pd') and not same(d.get('pd'), d.get('ss'))) for d in ds), 'of them several solids', sum(bool(d.get('pd') and not right(d, 'pd') and not same(d.get('pd'), d.get('ss')) and d['pd'][1] > 1) for d in ds))
    say('LIKE FREECAD', s, {w: sum(bool(same(d.get('pd'), d.get(w))) for d in ds) for w in WAYS}); say('LIKE SILICO', s, {w: sum(bool(same(d.get('ss'), d.get(w))) for d in ds) for w in WAYS})
    say('SAME SHAPES', s, collections.Counter(tuple(sorted(a for a, b in d['sig'].items() if b)) for d in ds).most_common(8))
for k in sets['silent']:
    d = rows.get(k[1])
    if d and right(d, 'pd'): say('ROW', k[1], 'want %.5f' % d['want'], {w: ('R' if right(d, w) else '%.5g/%d' % tuple(d[w][:2]) if d.get(w) else None) for w in WAYS}, 'silico far', far[k][0])
xs = [(k, rows[k[1]]) for k in sets['random'] if k[1] in rows]
say('RANDOM silico as it is', collections.Counter((near[k][0], 'FreeCAD right' if right(d, 'pd') else 'FreeCAD wrong') for k, d in xs)); say('RANDOM silico from the far end', collections.Counter((far[k][0], 'FreeCAD right' if right(d, 'pd') else 'FreeCAD wrong') for k, d in xs))
def agrees(b, d): return b is not None and same((b['v'],), d.get('pd'))
for s, ks in sets.items(): ys = [(k, rows[k[1]]) for k in ks if k[1] in rows]; say('AGREE with FreeCAD', s, len(ys), 'as it is', sum(agrees(near[k][1], d) for k, d in ys), 'from the far end', sum(agrees(far[k][1], d) for k, d in ys), 'neither', [k[1] for k, d in ys if not agrees(near[k][1], d) and not agrees(far[k][1], d)][:12])
# One thing changed at a time: how many of the tools built each way come out right.
def gridded(label, ks, which='grid'):
    tot = collections.defaultdict(lambda: [0, 0, 0]); n = 0
    for k in ks:
        g = rows.get(k[1], {}).get(which) or {}; n += bool(g)
        for a, b in g.items():
            if a not in ('why', 'faces', 'first in Silico'): tot[a][0] += b.count('R'); tot[a][1] += b.count('x'); tot[a][2] += b.count('!')
    say('GRID' if which == 'grid' else 'BASED', label, n, {a: 'right %d wrong %d refused %d' % tuple(v) for a, v in tot.items()})
ours = [k for k in sets['silent'] if k[1] in rows and right(rows[k[1]], 'pd')]
gridded('silent in Silico, right in FreeCAD', ours); gridded('silent in both', [k for k in sets['silent'] if k not in ours]); gridded('random', sets['random'][:150]); gridded('moved', sets['moved'][:60])
for label, ks in (('silent in Silico, right in FreeCAD', ours), ('silent in both', [k for k in sets['silent'] if k not in ours]), ('random', sets['random'][:150]), ('moved', sets['moved'][:60])): gridded(label, ks, 'based')
for k in ours: say('BASEROW', k[1], rows[k[1]].get('based'))
for k in ours: say('GRIDROW', k[1], {a.replace('plane, from the ', '').replace(' end', ''): b for a, b in (rows[k[1]].get('grid') or {}).items()})
# The controls: Silico's own shapes crossed in FreeCAD give Silico's number, FreeCAD's give FreeCAD's.
def close(a, b): return bool(a and b is not None and abs(a[0] - b) <= LINE * max(abs(b), 1e-9))
done = [k for k in picked if k[1] in rows]
say('CONTROL near', sum(bool(near[k][1] and close(rows[k[1]].get('ss'), near[k][1]['v'])) for k in done), 'far', sum(bool(far[k][1] and close(rows[k[1]].get('s_far'), far[k][1]['v'])) for k in done), 'FreeCAD', sum(bool(same(rows[k[1]].get('ff'), rows[k[1]].get('pd'))) for k in done), 'of', len(done), 'raised', sum(bool(d['raised']) for d in rows.values()))
apart("Silico's shapes in FreeCAD against Silico's result", [(k[1], rows[k[1]]['ss'][0], near[k][1]['v']) for k in done if near[k][1] and rows[k[1]].get('ss')])
apart("Silico's result against FreeCAD's", [(k[1], rows[k[1]]['pd'][0], near[k][1]['v']) for k in done if near[k][1] and rows[k[1]].get('pd')])
apart("FreeCAD's shapes put together again against FreeCAD's result", [(k[1], rows[k[1]]['ff'][0], rows[k[1]]['pd'][0]) for k in done if rows[k[1]].get('ff') and rows[k[1]].get('pd')])
say('NOT CONTROLLED', [(k[1], near[k][0], rows[k[1]].get('ss'), near[k][1] and near[k][1]['v']) for k in done if not (near[k][1] and close(rows[k[1]].get('ss'), near[k][1]['v']))][:20], "FreeCAD's", [(k[1], rows[k[1]].get('ff'), rows[k[1]].get('pd')) for k in done if not same(rows[k[1]].get('ff'), rows[k[1]].get('pd'))][:20])
# Silico's own two shapes turned together: how often the answer changes though the design doesn't.
for label, ks in (('silent in Silico, right in FreeCAD', ours), ('silent in both', [k for k in sets['silent'] if k not in ours]), ('random', sets['random'][:150])):
    ts = [rows[k[1]]['turned'] for k in ks if rows.get(k[1], {}).get('turned')]
    say('TURNED', label, len(ts), {t: sum(x.get(t) == 'R' for x in ts) for t in (ts[0] if ts else {})}, 'the answer changes with the turn in', sum(len(set(x.values())) > 1 for x in ts))
for k in ours: say('TURNEDROW', k[1], ''.join((rows[k[1]].get('turned') or {}).values()))
# Every ordinary design through FreeCAD once: which goes wrong more often, and where.
every = freecad([(k, 0) for k in nat], 150, 1200); say('FREECAD on every ordinary design', len(every), 'of', len(nat), '%.0f s in' % (time.time() - START), 'ended', len(ENDED), dict(list(ENDED.items())[-12:]))
def freecads(k):
    d = every.get(k[1]); z = d and d.get('pd')
    if not z: return 'no answer'
    w = ALL[k][1]; ok = abs(z[0] - w['want']) <= LINE * w['want']
    if ok: return 'right' if z[1] == 1 else 'right in pieces'
    return 'SILENT' if z[1] == 1 and z[2] and abs(z[0] - w['base']) > 1e-9 * w['base'] else 'wrong, and Silico would refuse it'
def group(n):
    p = n.split('_')[0]; t = '_'.join(n.split('_')[1:-2]); q = t.split('_')[0]
    if p in ('ball', 'cylinder', 'cone'): return p
    f = 'slanted side' if q.startswith('slant') else 'square' if q in ('tab', 'side', 'quarter', 'half', 'corner', 'slot', 'key', 'keyway', 'halfx', 'block', 'rib90') else 'rib at an angle' if q.startswith('rib') else 'polygon' if t[0].isdigit() else 'wedge or gusset'
    return f + (' at the rim' if '_rim' in t else ' at the widest' if '_wide' in t else '')
theirs = {k: freecads(k) for k in nat}
say('ALL', len(nat), 'Silico as it is', collections.Counter(near[k][0] for k in nat), 'from the far end', collections.Counter(far[k][0] for k in nat), 'FreeCAD', collections.Counter(theirs.values()))
for g in ['square', 'all'] + sorted({group(k[1]) for k in nat}):
    ks = [k for k in nat if g == 'all' or (group(k[1]).startswith('square') if g == 'square' else group(k[1]) == g)]
    say('TABLE', g, len(ks), '| silent: Silico', sum(near[k][0] == 'SILENT' for k in ks), 'from the far end', sum(far[k][0] == 'SILENT' for k in ks), 'FreeCAD', sum(theirs[k] == 'SILENT' for k in ks), '| refused though one solid is right or not: Silico', sum(near[k][0] == 'refused' for k in ks), 'from the far end', sum(far[k][0] == 'refused' for k in ks), 'FreeCAD', sum(theirs[k] == 'wrong, and Silico would refuse it' for k in ks))
say('CROSS as it is', sorted(collections.Counter((near[k][0], theirs[k]) for k in nat).items())); say('CROSS from the far end', sorted(collections.Counter((far[k][0], theirs[k]) for k in nat).items()))
for label, res in (('as it is', near), ('from the far end', far)):
    v = [(res[k][1]['v'], every[k[1]]['pd'][0]) for k in nat if res[k][1] and every.get(k[1], {}).get('pd')]; say('SAME NUMBER', label, 'to a millionth', sum(abs(a - b) <= 1e-6 * max(abs(b), 1e-9) for a, b in v), 'within 0.1%', sum(abs(a - b) <= LINE * max(abs(b), 1e-9) for a, b in v), 'of', len(v)); apart('every ordinary design ' + label, [(k[1], every[k[1]]['pd'][0], res[k][1]['v']) for k in nat if res[k][1] and every.get(k[1], {}).get('pd')])
    odd = [k for k in nat if res[k][0] == 'right' and theirs[k] == 'SILENT']; say('RIGHT IN SILICO, SILENT IN FREECAD', label, len(odd), collections.Counter(group(k[1]) for k in odd).most_common(12), [k[1] for k in odd[:12]])
    odd = [k for k in nat if res[k][0] == 'SILENT' and theirs[k].startswith('right')]; say('SILENT IN SILICO, RIGHT IN FREECAD', label, len(odd), collections.Counter(group(k[1]) for k in odd).most_common(12), [k[1] for k in odd[:40]])
# The turned part placed in other ways: how many designs each cures and how many it spoils.
FROM = {'away and back': 'as it is', 'away and back by a third': 'as it is', 'taken to its plane and placed as FreeCAD does': 'as it is', 'taken to its plane and placed exactly': 'as it is', 'made in place': 'as it is', 'made in its plane and placed as FreeCAD does': 'made in place', 'made in its plane and placed exactly': 'made in place'}
def judged(z, w):
    if not z: return 'no answer'
    if z[1] != 1 or not z[2] or abs(z[0] - w['base']) <= 1e-9 * w['base']: return 'refused'
    return 'right' if abs(z[0] - w['want']) <= LINE * w['want'] else 'SILENT'
P = {k: {w: judged(every[k[1]]['placed'].get(w), ALL[k][1]) for w in ['as it is'] + list(FROM)} for k in nat if every.get(k[1], {}).get('placed')}
raised = [(n, d['raised']['placed']) for n, d in every.items() if d['raised'].get('placed')]
say('PLACED', len(P), 'of', len(nat), 'raised', len(raised), raised[:4], 'in part', collections.Counter(d['placed']['why'] for d in every.values() if d.get('placed', {}).get('why')).most_common(4), 'bytes a design', sum(d.get('bytes', 0) for d in every.values()) // max(1, len(every)))
def silicos(v): return 'right' if v in ('right', 'small') else 'SILENT' if v == 'SILENT' else 'refused'
say('PLACED CONTROL as it is, against Silico', collections.Counter((silicos(near[k][0]), v['as it is']) for k, v in P.items()))
say('PLACED WAYS', {w: dict(collections.Counter(v[w] for v in P.values())) for w in ['as it is'] + list(FROM)})
def moves(ks, w, frm):
    c = [k for k in ks if P[k][frm] != 'right' and P[k][w] == 'right']; b = [k for k in ks if P[k][frm] == 'right' and P[k][w] != 'right']
    return {'cured': len(c), 'of them silent before': sum(P[k][frm] == 'SILENT' for k in c), 'spoiled': len(b), 'of them silent now': sum(P[k][w] == 'SILENT' for k in b), 'refused made silent': sum(P[k][frm] == 'refused' and P[k][w] == 'SILENT' for k in ks), 'silent made refused': sum(P[k][frm] == 'SILENT' and P[k][w] == 'refused' for k in ks)}
for w, frm in FROM.items(): say('PLACED MOVES', w, 'from', frm, moves(P, w, frm))
say('PLACED MOVES', 'the two turns away and back, one from the other', moves(P, 'away and back by a third', 'away and back'))
for g in sorted({group(k[1]) for k in P}):
    ks = [k for k in P if group(k[1]) == g]
    m = {w: moves(ks, w, frm) for w, frm in FROM.items()}; m = {w: 'cured %d spoiled %d' % (x['cured'], x['spoiled']) for w, x in m.items() if x['cured'] or x['spoiled']}
    say('PLACED GROUP', g, len(ks), 'wrong as they are', sum(P[k]['as it is'] != 'right' for k in ks), m)
mine = [k for k in P if near[k][0] == 'SILENT' and theirs[k].startswith('right')]
say('PLACED where Silico is silent and FreeCAD right', len(mine), {w: sum(P[k][w] == 'right' for k in mine) for w in ['as it is'] + list(FROM)}, 'right by any turn away and back', sum('right' in (P[k]['away and back'], P[k]['away and back by a third']) for k in mine))
L = {'right': 'R', 'SILENT': 'x', 'refused': '-', 'no answer': '?'}
for k in mine[:80]: say('PLACEDROW', k[1], ''.join(L[P[k][w]] for w in ['as it is'] + list(FROM)))
bad = [n for n, d in rows.items() if not n.startswith('kind-') and not (d.get('pd') and d.get('ss'))]
short = len(rows) + len(ENDED) < len(picked) + len(kinds) or len(every) < 0.9 * len(nat)
assert not short and len(bad) <= 0.1 * len(rows) and len(ENDED) <= 0.2 * max(len(rows), len(every)), 'FreeCAD part failed: %s ended %s' % (bad[:10], ENDED)
if os.environ.get('SMOKE'):
    say('CHECKS', 'Silico', sum(bool(close(rows[k[1]].get('ss'), near[k][1]['v'])) for k in done if near[k][0] in ('right', 'SILENT', 'small')), 'FreeCAD', sum(bool(same(rows[k[1]].get('ff'), rows[k[1]].get('pd'))) for k in done), 'of', len(done))
    assert all(close(rows[k[1]].get('ss'), near[k][1]['v']) for k in done if near[k][0] in ('right', 'SILENT', 'small')), "Silico's shapes don't give Silico's number in FreeCAD"
    assert sum(bool(same(rows[k[1]].get('ff'), rows[k[1]].get('pd'))) for k in done) >= 0.8 * len(done), "FreeCAD's shapes don't give FreeCAD's number"
    assert ALONE or any(rows[k[1]].get('grid') for k in done) and any(rows[k[1]].get('based') for k in done) and any(rows[k[1]].get('turned') for k in done), 'a grid is missing'
    assert len(P) >= 0.9 * len(nat) and all('no answer' not in v.values() for v in P.values()), 'a way of placing is missing'
    assert all(silicos(near[k][0]) == v['as it is'] for k, v in P.items()), "Silico's part and tool, as they are, don't give Silico's answer"
say('PYDONE')
