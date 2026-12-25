# Each check of a boolean's result against its operands, on every design: which silent wrong
# results it catches, which good ones it would warn about, and what it costs.
import collections, glob, json, math, os, re, statistics as st, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
OUT = '/dev/shm/third/'; SILICO = 'target/release/silico'; os.makedirs(OUT, exist_ok=True)
def say(*a): print('SAY', *a, flush=True)
def booleans(path):
    out = []
    if not os.path.exists(path): return out
    for l in open(path):
        a, _, b = l.partition(' | '); t, u = a.split(), b.split()
        d = {t[i]: float(t[i + 1]) for i in range(2, len(t) - 3, 2)}
        d.update({u[i]: float(u[i + 1]) for i in range(0, len(u) - 3, 2)})
        d.update(op=int(t[1]), valid=t[-2], said=t[-1], fresh=u[-2], shared=u[-1]); out.append(d)
    return out
def check(path, log):
    if os.path.exists(log): os.remove(log)
    r = subprocess.run([SILICO, 'check', '--fresh', '--json', path], capture_output=True, text=True, env=dict(os.environ, SILICO_PROBE='check=' + log))
    bs = booleans(log)
    if os.path.exists(log): os.remove(log)
    return r, bs
CHECKS = ('repeat', 'repeat, judged', 'near a seam, judged', 'warned by OCCT', 'repeat near a seam', 'only the tool', 'sum', 'sum, shared', 'box', 'points, few', 'points, more')
def alarms(b):
    a = set(); reach = b['fuzzy'] + 2e-7; slack = b['fuzzy'] * b['area'] + 2e-9 * (abs(b['va']) + abs(b['vt']))
    if b['said'] != 'ok' or abs(b['v'] - b['v0']) > slack:
        a.add('repeat')
        if b['nearest'] <= 3 * reach: a.add('repeat near a seam')
        # Judged by points: no warning where the first result passes them and the second doesn't.
        if b['more_wrong'] or not b['second_wrong']:
            a.add('repeat, judged')
            if b['nearest'] <= 3 * reach: a.add('near a seam, judged')
    if b['warned']: a.add('warned by OCCT')
    single = b['ntools'] == 1 and b['nargs'] == 1
    if single:
        for name, other, how in (('sum', b['fresh_v'], b['fresh']), ('sum, shared', b['shared_v'], b['shared'])):
            if how != 'ok' or abs(b['v'] + other - (b['va'] + (b['vt'] if b['op'] == 1 else 0))) > slack: a.add(name)
    if b['op'] == 1 and single and abs(b['v'] - b['vt']) <= slack: a.add('only the tool')
    tol = 20 * reach
    for k in '123':
        for side, s in (('lo', 1), ('hi', -1)):
            r, x, t = s * b['r' + side + k], s * b['a' + side + k], s * b['t' + side + k]  # smaller is further out
            if b['op'] == 1: bad = abs(r - min(x, t)) > tol
            elif b['op'] == 2: bad = r < x - tol or (x < t - tol and r > x + tol)
            else: bad = r < max(x, t) - tol
            if bad: a.add('box')
    if b['few_wrong']: a.add('points, few')
    if b['more_wrong']: a.add('points, more')
    return a
def codes(r): return set(re.findall(r'"code": ?"([a-z_]+)"', r.stdout)) - {'fingerprint_missing'}
def costs(name, bs):
    if not bs: return
    f = sum(b['first_us'] for b in bs); part = lambda *k: '%.1f%%' % (100 * sum(b[x] for b in bs for x in k) / f)
    say('COST', name, '|', len(bs), 'booleans', round(f / 1000), 'ms | repeat', part('again_us', 'volume2_us'), '| look for a seam', part('look_us'), '| result volume', part('volume_us'), '| operands volume', part('operands_us'),
        '| sum', part('fresh_us'), '| sum, shared', part('shared_us'), '| boxes', part('boxes_us'), '| points, few', part('few_us'), '| points, more', part('more_us'), '| second points', part('second_us'), '| boolean and repeat differ', sum('repeat' in alarms(b) for b in bs),
        '| points asked', sum(int(b['few_asked']) for b in bs), sum(int(b['more_asked']) for b in bs), 'left out', sum(int(b['few_left']) for b in bs), sum(int(b['more_left']) for b in bs), 'unknown', sum(int(b['more_unknown']) for b in bs))
def show(b): return {k: b[k] for k in ('op', 'ntools', 'v', 'v0', 'va', 'vt', 'fresh_v', 'shared_v', 'fuzzy', 'nearest', 'few_asked', 'few_wrong', 'more_asked', 'more_wrong', 'more_x', 'more_y', 'more_z')}
silent = []
def designs(folder, want):
    want = json.load(open(want)); nat, byshape, bytool, byplaces = (collections.Counter() for _ in range(4))
    def one(path):
        n = os.path.basename(path)[:-7]; return (n,) + check(path, OUT + n + '.log')
    kinds = collections.Counter(); caught = collections.Counter(); false = collections.Counter(); every = []; bands = collections.defaultdict(list); wrong_none = collections.Counter(); stages = collections.Counter(); split = collections.Counter()
    with ThreadPoolExecutor(4) as pool:
        for n, r, bs in pool.map(one, sorted(glob.glob(folder + '/*.silico'))):
            if not bs: kinds['no boolean'] += 1; say('NOBOOLEAN', folder, n, sorted(codes(r)), r.stdout[:160].replace('\n', ' ')); continue
            b = bs[-1]; w = want[n] if isinstance(want[n], dict) else {'want': want[n][0], 'off': 0}; every.append(b); v = w['want']; scale = w.get('base', v)
            e = abs(b['v'] - v) / max(v, 1e-9 * scale); reach = b['fuzzy'] * b['area'] / max(v, 1e-9 * scale)
            refused = bool(codes(r) & {'kernel_failed', 'invalid_result'})
            kind = 'refused' if refused else 'right' if e < 1e-6 else 'within the setting' if e < max(1e-3, 0) and abs(b['v'] - v) <= 3 * b['fuzzy'] * b['area'] else 'off by 0.1% at most' if e < 1e-3 else 'SILENT'
            op = {0: 'intersection', 1: 'join', 2: 'cut'}[b['op']]; a = alarms(b); kinds[(op, kind)] += 1
            e0 = abs(b['v0'] - v) / max(v, 1e-9 * scale)
            if b['said'] != 'ok' or e0 > 1e-3: wrong_none[(op, kind)] += 1
            for c in CHECKS:
                if c in a: (caught if kind == 'SILENT' else false)[(op, c) if kind in ('SILENT', 'right', 'within the setting', 'off by 0.1% at most') else (op, 'refused anyway', c)] += 1
            if kind == 'SILENT':
                silent.append(folder + '/' + n + '.silico'); one_solid = b['solids0'] == 1 and b['said'] == 'ok'
                kinds[(op, 'SILENT, the right one a single solid' if one_solid else 'SILENT, the right one several')] += 1
                say('SILENT', n, 'off', round(w['off'], 3), 'want', round(v, 6), 'got', round(b['v'], 6), 'none', round(b['v0'], 6), 'solids', int(b['solids']), int(b['solids0']), 'caught by', sorted(a), 'codes', sorted(codes(r)), 'f %.3g' % b['fuzzy'])
                say('WRONG-AT', n, *(round(b['more_' + k], 4) for k in 'xyz'))
            elif kind != 'refused' and a - {'repeat', 'repeat near a seam', 'warned by OCCT', 'sum', 'sum, shared'}: say('FALSE', n, kind, sorted(a), 'want', v, show(b))
            # Where the run with the setting parts from the run with none, on the seamed walls.
            stage = 'curves' if b['curves'] != b['curves0'] or abs(b['length'] - b['length0']) > 1e-3 * max(1e-9, b['length0']) else 'edges' if b['edges'] != b['edges0'] else 'a wall loses a piece' if b['lost'] > 1e-3 and b['lost0'] < 1e-6 else 'later'
            way = 'on' if not w['off'] and re.search('rim|cap', n) else 'corner, off' if re.search('rim|cap', n) else 'middle plane' if 'natural' not in folder else 'natural'
            stages[(way, kind, stage)] += 1
            if kind == 'SILENT': say('STAGE', n, stage, 'curves', int(b['curves']), int(b['curves0']), 'length', round(b['length'], 5), round(b['length0'], 5), 'edges', int(b['edges']), int(b['edges0']), 'pieces', int(b['pieces']), int(b['pieces0']), 'lost %.3g %.3g' % (b['lost'], b['lost0']))
            if b['seams']:
                es = abs(b['split_v'] - v) / max(v, 1e-9 * scale); split[(op, kind, 'split right' if es < 1e-6 or (es < 1e-3 and abs(b['split_v'] - v) <= 3 * b['fuzzy'] * b['area']) else 'split wrong')] += 1
            if 'natural' in folder:
                shape, tool, what, zq = n.split('_', 1)[0], '_'.join(n.split('_')[1:-2]), n.split('_')[-2], n.split('_')[-1]
                good_none = b['said'] == 'ok' and e0 < 1e-6
                changes = abs(v - w['base']) > 1e-9 * w['base'] and v > 1e-9 * w['base']
                state = 'silent' if kind == 'SILENT' else 'right' if kind != 'refused' else 'refused, and rightly' if not changes or (good_none and b['solids0'] != 1) else 'REFUSED WRONGLY' if good_none else 'refused, unknown'
                none = 'none right' if good_none or (e0 < 1e-3 and abs(b['v0'] - v) <= 3 * b['fuzzy'] * b['area']) else 'NONE WRONG'
                nat[(what, state, none)] += 1; byshape[(shape, state)] += 1; bytool[(re.sub('_(rim|wide)$', '', tool), state)] += 1; byplaces[(zq, state)] += 1
                if state in ('silent', 'REFUSED WRONGLY'): say('NATURAL', state, n, 'want', round(v, 4), 'base', round(w['base'], 4), 'tool', round(w['tool'], 4), 'got', round(b['v'], 4), 'none', round(b['v0'], 4), 'solids', int(b['solids']), int(b['solids0']), 'caught by', sorted(a), 'f %.3g' % b['fuzzy'])
            fam = n.rsplit('-', 1)[0]; bands[fam].append((w['off'], kind))
    for k, v in sorted(kinds.items(), key=str): say('KIND', folder, k, v)
    for k, v in sorted(caught.items(), key=str): say('CAUGHT', folder, k, v)
    for k, v in sorted(false.items(), key=str): say('FALSE-ALARMS', folder, k, v)
    for k, v in sorted(wrong_none.items(), key=str): say('NONE-WRONG', folder, k, v)
    for k, v in sorted(stages.items(), key=str): say('STAGES', folder, k, v)
    for k, v in sorted(split.items(), key=str): say('SPLIT', folder, k, v)
    some = [b for b in every if b['seams']]
    if some: say('SPLITCOST', folder, len(some), '%.1f%%' % (100 * sum(b['split_us'] for b in some) / sum(b['first_us'] for b in some)))
    costs(folder, every)
    for name, c in (('NAT', nat), ('NATSHAPE', byshape), ('NATTOOL', bytool), ('NATPLACES', byplaces)):
        for k, v in sorted(c.items()): say(name, k, v)
    if folder.endswith('chosen'):
        for fam, xs in sorted(bands.items()):
            if any(k == 'SILENT' for _, k in xs): say('BAND', fam, ' '.join('%+.2f:%s' % (m, {'right': 'ok', 'within the setting': 'ok', 'off by 0.1% at most': 'small', 'refused': 'REF', 'SILENT': 'SILENT'}[k]) for m, k in sorted(xs)))
def good(name, bs):
    say('SET', name, len(bs), 'booleans', dict(collections.Counter(c for b in bs for c in alarms(b)))); costs(name, bs)
    say('GENERAL', name, 'booleans on a turned wall OCCT has no formula for', sum(b['general'] > 0 for b in bs), 'on any seamed wall', sum(b['seams'] > 0 for b in bs), 'of', len(bs))
    say('GOODSPLIT', name, 'split differs', sum(abs(b['split_v'] - b['v']) > 3 * b['fuzzy'] * b['area'] + 1e-9 * b['v'] for b in bs if b['seams']), 'of', sum(b['seams'] > 0 for b in bs))
    for b in bs:
        a = alarms(b)
        if a: say('ALARM', name, sorted(a), b['valid'], b['said'], show(b))
designs('probe/natural', 'probe/natural-want.json')
designs('probe/drawn/chosen', 'probe/drawn/chosen-want.json')
designs('probe/docs2', 'probe/docs2/want.json')
designs('probe/drawn/heldout', 'probe/drawn/heldout-want.json')
# Models Silico is known to have right: the oracle's, the golden ones, the snapped designs, and
# the oracle's generated sweep, each of them agreeing with FreeCAD.
for name, files in (('oracle', 'tests/oracle/*.silico'), ('golden', 'tests/golden/*.silico'), ('snapped', 'probe/docs/*.silico')):
    good(name, [b for f in sorted(glob.glob(files)) for b in check(f, OUT + 'o.log')[1]])
if os.path.exists(OUT + 'sweep.log'): good('sweep', booleans(OUT + 'sweep.log'))
pick = [p for p in silent if '-pinned' not in p and not re.search('body', p)]
seen = collections.Counter(); some = []
for p in pick:
    k = re.sub(r'-[^-]*$', '', os.path.basename(p))
    if seen[k] < 2: seen[k] += 1; some.append(p)
natural = [p for p in silent if 'natural' in p]
step = max(1, len(natural) // 120)
open(OUT + 'for-freecad', 'w').write('\n'.join(os.path.abspath(p) for p in natural[::step][:150]))
say('FIFTHDONE', len(silent), 'silent')
