# The points asked of every result, with no second run, and only of a result that left its base as it was: ordinary designs
# with the seam away from the features: which are silently wrong, whether the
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
a = fou = open('probe/fourth.py').read(); exec(a[a.index('CHECKS = ('):a.index('def codes(')])
def probed(f, how):
    log = f + '.' + how
    if os.path.exists(log): os.remove(log)
    subprocess.run([SILICO, 'check', '--fresh', '--json', f], capture_output=True, text=True, env=dict(os.environ, SILICO_PROBE=how + '=' + log)); return log
def group(n):
    t = '_'.join(n.split('_')[1:-2]); return re.sub(r'^(rib(?!90)|slant)\d+', r'\1', t) + ' ' + n.split('_')[-2]
R = random.Random(38)
for by in ('as drawn', 'tool', 'part'):
    with ThreadPoolExecutor(N) as pool: res = dict(pool.map(lambda k: light(k, by), nat))
    silent = sorted(k for k in nat if res[k][0] == 'SILENT'); good = [k for k in nat if res[k][0] in ('right', 'small')]
    share = {k: abs(res[k][1]['v'] - ALL[k][1]['base']) / ALL[k][1]['base'] for k in silent + good}
    still = [k for k in good if share[k] <= 1e-4]; rest = [k for k in good if share[k] > 1e-4]
    sample = R.sample(rest, min(len(rest), 40 if SMOKE else 1500)); say('SET', by, len(nat), dict(C(v[0] for v in res.values())), 'good that barely change the base', len(still), '%.0f s in' % (time.time() - START))
    def one(k):
        f = design(k, by); log = probed(f, 'built'); done = [x['DONE'] for x in parse(log).values() if 'DONE' in x]; os.path.exists(log) and os.remove(log)
        log = probed(f, 'check'); bs = booleans(log); os.path.exists(log) and os.remove(log); os.remove(f)
        return k, (done[-1] if done else None, bs[-1] if bs else None)
    with ThreadPoolExecutor(N) as pool: rows = dict(pool.map(one, silent + still + sample))
    say('NO ANSWER', by, sum(not v[0] or not v[1] for v in rows.values())); rows = {k: v for k, v in rows.items() if v[0] and v[1]}
    S, B, G = [k for k in silent if k in rows], [k for k in still if k in rows], [k for k in sample if k in rows]
    exact = {k: abs(res[k][1]['v'] - ALL[k][1]['want']) <= 1e-6 * ALL[k][1]['want'] for k in B + G}
    for t, looks in (('every boolean', lambda k: True), ('a rounded turned wall', lambda k: rows[k][0]['general'] > 0)):
        s, g = [k for k in S if looks(k)], [k for k in G if looks(k)]; every = s + g
        for c in CHECKS:
            hit = [k for k in s if c in alarms(rows[k][1])]; bad = [k for k in g if c in alarms(rows[k][1])]
            say('CHECK', by, t, c, '| catches', len(hit), 'of', len(S), '| flags', len(bad), 'of', len(G), 'good, right to a millionth', sum(exact[k] for k in bad))
        for w in ('few', 'more'):
            cost = sorted(rows[k][1][w + '_us'] / rows[k][1]['first_us'] for k in every)
            if cost: say('COST', by, t, w, 'points', '%.0f asked, median' % st.median(rows[k][1][w + '_asked'] for k in every), 'times the boolean: median %.2f, 9 in 10 under %.2f, most %.1f; all %.2f' % (st.median(cost), cost[len(cost) * 9 // 10], cost[-1], sum(rows[k][1][w + '_us'] for k in every) / sum(rows[k][1]['first_us'] for k in every)), 'ms median %.1f' % st.median(rows[k][1][w + '_us'] / 1000 for k in every))
    # The plain comparison: only a boolean that left its base as it was is asked, and only a few points.
    for t in (1e-6, 1e-5, 1e-4):
        s, g = [k for k in S if share[k] <= t], [k for k in B if share[k] <= t]
        say('PLAIN', by, 'changed by at most %g of the base' % t, '| silent', len(s), 'of', len(S), C(k[1].split('_')[-2] for k in s), 'few points tell of', sum(rows[k][1]['few_wrong'] > 0 for k in s), 'more', sum(rows[k][1]['more_wrong'] > 0 for k in s), 'the sum', sum('sum' in alarms(rows[k][1]) for k in s), '| good', len(g), 'of', len(good), 'few points flag', sum(rows[k][1]['few_wrong'] > 0 for k in g), 'more', sum(rows[k][1]['more_wrong'] > 0 for k in g), '| few points take ms median', '%.1f' % st.median([rows[k][1]['few_us'] / 1000 for k in s + g] or [0]))
    for k in S:
        a, b = rows[k]; say('ROW', by, k[1], 'want %.5f base %.5f got %.5f changed %.3g common %.5f by the kernel %.5f, few %d of %d, more %d of %d, solid %s' % (ALL[k][1]['want'], ALL[k][1]['base'], b['v'], share[k], ALL[k][1]['inside'], b['fresh_v'], b['few_wrong'], b['few_asked'], b['more_wrong'], b['more_asked'], sorted(alarms(b))))
    for k in [k for k in B + G if rows[k][1]['few_wrong'] or rows[k][1]['more_wrong']][:20]: b = rows[k][1]; say('ALARM', by, k[1], 'want %.6f got %.6f changed %.3g, few %d of %d, more %d of %d at %.6f %.6f %.6f' % (ALL[k][1]['want'], b['v'], share[k], b['few_wrong'], b['few_asked'], b['more_wrong'], b['more_asked'], b['more_x'], b['more_y'], b['more_z']))
say('PLAINDONE')
