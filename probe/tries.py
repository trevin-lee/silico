# What each tried change does to the silent wrong results, and to the good ones: changes inside
# OCCT (switched on by SILICO_OCCT_TRY), and the seam turned 37.7 degrees away from the drawing.
import collections, glob, json, math, os, random, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
OUT = '/dev/shm/tries/'; SILICO = 'target/release/silico'; os.makedirs(OUT, exist_ok=True); START = time.time()
def say(*a): print('TRY', *a, flush=True)
def run(path, log, letters=''):
    if os.path.exists(log): os.remove(log)
    r = subprocess.run([SILICO, 'check', '--fresh', '--json', path], capture_output=True, text=True, env=dict(os.environ, SILICO_PROBE='light=' + log, SILICO_OCCT_TRY=letters))
    out = []
    if os.path.exists(log):
        for l in open(log):
            t = l.split(); out.append({t[i]: float(t[i + 1]) for i in range(1, len(t) - 1, 2)})
        os.remove(log)
    return set(re.findall(r'"code": ?"([a-z_]+)"', r.stdout)) - {'fingerprint_missing'}, out
def judge(codes, bs, w):
    if not bs: return 'no boolean', None
    b = bs[-1]; v = w['want']; m = max(v, 1e-9 * w.get('base', v)); e = abs(b['v'] - v) / m
    if codes & {'kernel_failed', 'invalid_result'}: return 'refused', b
    return ('right' if e < 1e-6 or (e < 1e-3 and abs(b['v'] - v) <= 3 * b['fuzzy'] * b['area']) else 'small' if e < 1e-3 else 'SILENT'), b
SETS = [('natural', 'probe/natural', 'probe/natural-want.json'), ('chosen', 'probe/drawn/chosen', 'probe/drawn/chosen-want.json'), ('docs2', 'probe/docs2', 'probe/docs2/want.json'), ('heldout', 'probe/drawn/heldout', 'probe/drawn/heldout-want.json')]
ALL = {}
for name, folder, want in SETS:
    want = json.load(open(want))
    for f in sorted(glob.glob(folder + '/*.silico')):
        n = os.path.basename(f)[:-7]; w = want[n]; ALL[(name, n)] = (f, w if isinstance(w, dict) else {'want': w[0]})
def sweep(keys, letters='', turned=False):
    def one(k):
        f, w = ALL[k]; tag = '%s-%s-%s' % (k[0], k[1], letters + ('t' if turned else ''))
        if turned:
            d = json.load(open(f)); c, s = math.cos(math.radians(-37.7)), math.sin(math.radians(-37.7)); tools = [x for x in d['features'] if x['type'] == 'sketch' and x['id'] != 's0000001']
            if len(tools) != 1 or tools[0]['plane'] != 'xy' or tools[0].get('circles'): return k, ('not turned', None)
            for p in tools[0]['points']: x, y = p['x'], p['y']; p['x'], p['y'] = round(x * c - y * s, 6) + 0.0, round(x * s + y * c, 6) + 0.0
            f = OUT + tag + '.silico'; json.dump(d, open(f, 'w'))
        codes, bs = run(f, OUT + tag + '.log', letters)
        if turned: os.remove(f)
        return k, judge(codes, bs, w)
    with ThreadPoolExecutor(4) as pool: return dict(pool.map(one, keys))
def stages(b): return b and ' '.join('%s %.6g' % (x, b[x]) for x in ('curves', 'length', 'edges', 'pieces', 'lost'))
def against(label, base, now):
    c = collections.Counter(); 
    for k, (kind, _) in now.items(): c[(k[0], base[k][0], kind)] += 1
    for k, v in sorted(c.items()):
        if k[1] != k[2] or k[1] == 'SILENT': say('MOVED', label, k, v)
    cured = sum(v for (s, a, b), v in c.items() if a == 'SILENT' and b in ('right', 'refused')); still = sum(v for (s, a, b), v in c.items() if a == 'SILENT' and b == 'SILENT')
    spoiled = sum(v for (s, a, b), v in c.items() if a in ('right', 'small') and b in ('SILENT', 'refused', 'no boolean')); mended = sum(v for (s, a, b), v in c.items() if a == 'refused' and b == 'right'); fresh = sum(v for (s, a, b), v in c.items() if a == 'refused' and b == 'SILENT')
    say('SUM', label, 'of', len(now), '| silent before', cured + still, 'cured', cured, 'still silent', still, '| right before, spoiled', spoiled, '| refused before, now right', mended, 'now silent', fresh, '| %.0f s in' % (time.time() - START))
    # What the walls that carry a seam are split into, where both runs are right.
    both = [(base[k][1], b) for k, (kind, b) in now.items() if kind == 'right' and base[k][0] == 'right']
    say('PIECES', label, 'of', len(both), 'right both ways: more pieces', sum(b['pieces'] > a['pieces'] for a, b in both), 'fewer', sum(b['pieces'] < a['pieces'] for a, b in both), 'the same', sum(b['pieces'] == a['pieces'] for a, b in both), '| in all', sum(a['pieces'] for a, _ in both), 'before', sum(b['pieces'] for _, b in both), 'now | the same volume to the last bit', sum(a['v'] == b['v'] for a, b in both))
    n = 0
    for k, (kind, b) in sorted(now.items()):
        a = base[k][0]
        if (a in ('right', 'small', 'refused') and kind == 'SILENT') or (a in ('right', 'small') and kind != a and kind != 'right') or (a == 'SILENT' and kind == 'SILENT'):
            n += 1
            if n <= 60: say('CASE', label, k, a, 'to', kind, 'want', round(ALL[k][1]['want'], 5), 'got', b and round(b['v'], 5), 'before', stages(base[k][1]), 'now', stages(b))
    return cured - 3 * spoiled - 3 * fresh + mended
base = sweep(list(ALL))
for k, v in sorted(collections.Counter((k[0], kind) for k, (kind, _) in base.items()).items()): say('BASE', k, v)
R = random.Random(7); by = collections.defaultdict(list)
for k, (kind, _) in base.items(): by[kind].append(k)
some = lambda kind, n: R.sample(by[kind], min(n, len(by[kind])))
keys = some('SILENT', 700) + some('refused', 250) + some('right', 350) + by['small'][:50]
say('CHOSEN', len(keys), {k: len(v) for k, v in by.items()})
scores = {}
for letters in ('A', 'B', 'C', 'D', 'E', 'F', 'G', 'AB', 'AF', 'AE', 'DE', 'ABEF', 'ABCEFG'):
    scores[letters] = against('on ' + letters, base, sweep(keys, letters))
say('SCORES', sorted(scores.items(), key=lambda x: (-x[1], len(x[0]))))
best = sorted(scores.items(), key=lambda x: (-x[1], len(x[0])))
single = [x for x in best if len(x[0]) == 1][0][0]; top = best[0][0]
against('turned 37.7 degrees, all', base, sweep(list(ALL), '', True))
for letters in dict.fromkeys((top, single)): against('on ' + letters + ', all', base, sweep(list(ALL), letters))
open(OUT + 'best', 'w').write('\n'.join(dict.fromkeys((top, single))) + '\n')
say('TRIESDONE')
