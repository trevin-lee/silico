import collections, copy, glob, json, math, os, re, statistics as st, subprocess
from concurrent.futures import ThreadPoolExecutor
OUT = '/dev/shm/third/'; SILICO = 'target/release/silico'
os.makedirs(OUT, exist_ok=True)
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
def check(path, log, *more):
    if os.path.exists(log): os.remove(log)
    r = subprocess.run([SILICO, 'check', '--fresh', '--json', path], capture_output=True, text=True, env=dict(os.environ, SILICO_PROBE='check=' + log))
    return r, booleans(log)
def codes(r): return re.findall(r'"code": ?"([a-z_]+)"', r.stdout)
def slack(b): return b['fuzzy'] * b['area'] + 2e-9 * (abs(b['va']) + abs(b['vt']))
def alarms(b):
    a = []
    if b['said'] != 'ok' or abs(b['v'] - b['v0']) > slack(b): a.append('C')
    def ident(other, how):
        if how != 'ok': return True
        want = b['va'] + b['vt'] if b['op'] == 1 else b['va']
        return abs(b['v'] + other - want) > slack(b)
    if not (b['op'] == 1 and b['ntools'] > 1):
        if ident(b['fresh_v'], b['fresh']): a.append('sum')
        if ident(b['shared_v'], b['shared']): a.append('shared-sum')
    if b['op'] == 1:
        if max(b['args_out'], b['tools_out']) > 2 * b['fuzzy'] + 1e-6: a.append('box')
        if abs(b['v'] - b['vt']) <= slack(b): a.append('only-the-tool')
        if b['v'] < max(b['va'], b['vt']) - slack(b): a.append('smaller')
    return ','.join(a) or 'none'
def costs(name, bs):
    if not bs: return
    f = sum(b['first_us'] for b in bs)
    part = lambda *k: '%.1f%%' % (100 * sum(b[x] for b in bs for x in k) / f)
    say('COST', name, len(bs), 'booleans, ms', round(f / 1000), '| repeat with none', part('again_us', 'volume2_us'), '| result volume', part('volume_us'),
        '| operands volume', part('operands_us'), '| companion', part('fresh_us'), '| companion, shared intersection', part('shared_us'), '| boxes', part('boxes_us'), '| seam look', part('look_us'))
def near(name, bs):
    for k in ('near_plane', 'near_seam'):
        h = collections.Counter('exact or none' if b[k] > 1 else '1e%d' % math.floor(math.log10(b[k])) for b in bs)
        say('NEAR', name, k, dict(h), 'within 3 of the setting:', sum(1 for b in bs if b[k] < 3 * (b['fuzzy'] + 2e-7)))

# The hand-worked documents.
want = json.load(open('probe/docs2/want.json'))
def one(path):
    n = os.path.basename(path)[:-7]
    r, bs = check(path, OUT + n + '.log'); return n, r, bs
tally = collections.Counter(); every = []
with ThreadPoolExecutor(4) as pool:
    for n, r, bs in pool.map(one, sorted(glob.glob('probe/docs2/*.silico'))):
        if not bs: say('NOBOOLEAN', n, r.stdout[:200], r.stderr[:200]); continue
        b = bs[-1]; every.append(b); w = want[n][0]; e = abs(b['v'] - w) / w
        kind = 'refused' if 'kernel_failed' in codes(r) else 'right' if e < 1e-6 else 'small' if e < 1e-3 else 'LARGE'
        a = alarms(b); tally[(n.split('-')[0], kind, a)] += 1
        if kind == 'LARGE' or (kind == 'right' and a != 'none'):
            say('DOC', n, kind, a, {k: b[k] for k in ('v', 'v0', 'va', 'vt', 'fresh_v', 'shared_v', 'args_out', 'tools_out', 'fuzzy', 'nearest')}, 'want', w)
for k, v in sorted(tally.items()): say('TALLY', v, k)
costs('the 908 documents', every); near('the 908 documents', every)

# The oracle's and the golden documents, and the snapped designs.
for name, files in (('oracle', 'tests/oracle/*.silico'), ('golden', 'tests/golden/*.silico'), ('snapped designs', 'probe/docs/*.silico')):
    bs, per = [], []
    for f in sorted(glob.glob(files)):
        r, x = check(f, OUT + 'o.log')
        for b in x:
            a = alarms(b); per.append(a)
            if a != 'none': say('WARN', name, os.path.basename(f), a, {k: b[k] for k in ('op', 'ntools', 'v', 'v0', 'va', 'vt', 'fresh_v', 'shared_v', 'args_out', 'tools_out', 'fuzzy', 'valid', 'said')})
        bs += x
    say('SET', name, len(bs), 'booleans', dict(collections.Counter(per))); costs(name, bs); near(name, bs)
bs = check('tests/oracle/patterns.silico', OUT + 'o.log')[1]
if os.path.exists('probe/docs/zz-plate-400-holes.silico'): costs('the 400-hole plate', check('probe/docs/zz-plate-400-holes.silico', OUT + 'o.log')[1])

# The joins saved by `silico fmt` first, and the knob: everything `silico check` says.
for f in sorted(glob.glob('probe/docs2/join-one-above-turn+3.5e-05-L17*.silico') + glob.glob('probe/docs2/half-barrel-off-5e-05-L12-D12.silico')
                + glob.glob('probe/docs2/half-barrel-off-1e-04-L30-D30.silico') + glob.glob('probe/docs2/half-barrel-off+0e+00-L12-D12.silico')):
    n = os.path.basename(f)[:-7]; dst = OUT + n + '.silico'
    open(dst, 'w').write(open(f).read())
    r = subprocess.run([SILICO, 'fmt', dst], capture_output=True, text=True)
    say(n, 'fmt exit', r.returncode, (r.stdout + r.stderr)[:300].replace('\n', ' / '))
    for p, w in ((f, 'as drawn'), (dst, 'saved')):
        r, bs = check(p, OUT + 'o.log')
        plain = subprocess.run([SILICO, 'check', '--fresh', p], capture_output=True, text=True)
        say(n, w, 'exit', r.returncode, 'volumes', [b['v'] for b in bs], 'codes', codes(r), '|', (plain.stdout + plain.stderr)[:700].replace('\n', ' / '))
# A finer walk of the block's offset, for the drawn knob and two other blocks.
for base_name, D in (('half-barrel-off+0e+00-L12-D12', 12), ('half-barrel-off+0e+00-L30-D30', 30), ('half-r30-off+0e+00-L12-D12', 12)):
    base = json.load(open('probe/docs2/%s.silico' % base_name)); steps = []
    for i in range(-80, 81):
        off = i * 2e-6; d = copy.deepcopy(base)
        for p in [x for x in d['features'] if x['id'] == 's0000002'][0]['points']:
            p['y'] = float('%.6f' % ((0 if abs(p['y']) < 1 else D) + off)) + 0.0
        path = OUT + 'walk.silico'; json.dump(d, open(path, 'w'))
        r, bs = check(path, OUT + 'o.log'); b = bs[-1]
        half = abs(b['v'] - b['v0']) / b['v0']
        k = 'refused' if 'kernel_failed' in codes(r) else 'right' if half < 1e-5 else 'SILENT'
        steps.append((round(off * 1e6), k, round(b['v'], 3), alarms(b), b['fuzzy']))
    last = None
    for s in steps:
        if s[1:4] != last: say('WALK', base_name, 'from', s[0], 'nm:', *s[1:]); last = s[1:4]
