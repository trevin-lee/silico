import collections, glob, json, os, random, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
src = open('probe/tries.py').read().split("def sweep(")[0].replace("print('TRY'", "print('SEV'"); exec(src)
N = os.cpu_count(); D = '/dev/shm/seventh/'; os.makedirs(D, exist_ok=True)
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
def sweep(keys, far):
    with ThreadPoolExecutor(N) as pool: return dict(pool.map(lambda k: check(k, far), keys))
keys = [k for k in ALL if k[0] != 'docs2']
if os.environ.get('SMOKE'): keys = [k for k in keys if k[0] == 'natural' and re.match(r'(ball_rib120_left_wide_pocket_floor|round_6gon_corners_wide_corner0_pad_through|barrel_slant135_out_rim_pad_flush|barrel_slot_|cone_rib30_left_rim_pad_low)', k[1])]
near, far = sweep(keys, False), sweep(keys, True)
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
picked = list(dict.fromkeys(k for v in sets.values() for k in v)); say('PICKED', {a: len(b) for a, b in sets.items()}, len(picked))
def dump(k): check(k, False, D + k[1] + '-near'); check(k, True, D + k[1] + '-far')
with ThreadPoolExecutor(N) as pool: list(pool.map(dump, picked))
def part(i):
    f = D + 'list-%d' % i; json.dump([[k[1], os.path.abspath(ALL[k][0]), ALL[k][1]['want']] for k in picked[i::N]], open(f, 'w'))
    r = subprocess.run(['bash', 'probe/fc.sh', 'probe/fc7.py'], capture_output=True, text=True, env=dict(os.environ, FC7=f)); return [l for l in r.stdout.split('\n') if l.startswith(('FC7', 'SIG'))] or ['FAILED ' + r.stdout[-400:] + r.stderr[-400:]]
with ThreadPoolExecutor(N) as pool: lines = [l for ls in pool.map(part, range(N)) for l in ls]
rows = {}
for l in lines:
    if l.startswith('FC7 '): d = json.loads(l[4:]); rows[d['name']] = d
    else: print(l[:3000], flush=True)
say('FREECAD ran', len(rows), 'of', len(picked), '%.0f s in' % (time.time() - START)); json.dump(rows, open(D + 'rows.json', 'w'))
WAYS = ['pd', 'pd_far', 'pd_walk', 'pd_walk_far', 'ff', 'fs', 'sf', 'ss', 's_far', 'f_far', 'ss_none']
right = lambda d, w: d.get(w) and abs(d[w][0] - d['want']) <= 1e-6 * d['want']
same = lambda a, b: a and b and abs(a[0] - b[0]) <= 1e-6 * max(abs(a[0]), 1e-9)
for s, ks in sets.items():
    ds = [rows[k[1]] for k in ks if k[1] in rows]; say('RIGHT', s, len(ds), {w: sum(bool(right(d, w)) for d in ds) for w in WAYS})
    say('LIKE FREECAD', s, {w: sum(bool(same(d.get('pd'), d.get(w))) for d in ds) for w in WAYS}); say('LIKE SILICO', s, {w: sum(bool(same(d.get('ss'), d.get(w))) for d in ds) for w in WAYS})
    say('SAME SHAPES', s, collections.Counter(tuple(sorted(a for a, b in d['sig'].items() if b)) for d in ds).most_common(8))
for k in sets['silent']:
    d = rows.get(k[1])
    if d and right(d, 'pd'): say('ROW', k[1], 'want %.5f' % d['want'], {w: ('R' if right(d, w) else '%.5g/%d' % tuple(d[w][:2]) if d.get(w) else None) for w in WAYS}, 'silico far', far[k][0])
xs = [(k, rows[k[1]]) for k in sets['random'] if k[1] in rows]
say('RANDOM silico as it is', collections.Counter((near[k][0], 'FreeCAD right' if right(d, 'pd') else 'FreeCAD wrong') for k, d in xs)); say('RANDOM silico from the far end', collections.Counter((far[k][0], 'FreeCAD right' if right(d, 'pd') else 'FreeCAD wrong') for k, d in xs))
def agrees(b, d): return b is not None and same((b['v'],), d.get('pd'))
for s, ks in sets.items(): ys = [(k, rows[k[1]]) for k in ks if k[1] in rows]; say('AGREE with FreeCAD', s, len(ys), 'as it is', sum(agrees(near[k][1], d) for k, d in ys), 'from the far end', sum(agrees(far[k][1], d) for k, d in ys), 'neither', [k[1] for k, d in ys if not agrees(near[k][1], d) and not agrees(far[k][1], d)][:12])
assert len(rows) == len(picked) and not any('raised' in d for d in rows.values()), 'FreeCAD part failed'
say('PYDONE')
