# The run after tries.py: the corner search at the setting once (A) on every design; the seam
# itself turned, by the turned part's own sketch drawn on a plane 37.7 degrees round, no tool
# touched; and what D leaves of the ordinary designs. Each design that changes is named.
import collections, json, os, re
exec(open('probe/tries.py').read().split("base = sweep(list(ALL))")[0].replace("print('TRY'", "print('SIX'"))
TURNED = {'id': 'w0000001', 'type': 'plane', 'v': 1, 'name': 'Turned', 'method': {'type': 'angle', 'from': 'xz', 'hinge': 'z', 'angle': 37.7}, 'reversed': False}
def turned(keys):
    def one(k):
        d = json.load(open(ALL[k][0])); s = [x for x in d['features'] if x['id'] == 's0000001'][0]
        if s['plane'] != 'xz' or d['features'][1]['type'] != 'revolve': return k, ('not a turned part', None)
        s['plane'] = {'feature': 'w0000001', 'x': '+x', 'reversed': False}; d['features'].insert(0, TURNED)
        f = OUT + 'turned-%s-%s' % k; json.dump(d, open(f + '.silico', 'w')); codes, bs = run(f + '.silico', f + '.log'); os.remove(f + '.silico')
        kind = judge(codes, bs, ALL[k][1])
        if not bs and k[1] == first: say('ODD', k, sorted(codes))
        return k, kind
    first = keys[0][1]
    with ThreadPoolExecutor(4) as pool: return dict(pool.map(one, keys))
def family(k):
    n = k[1]; return k[0] + ' ' + ('_'.join(n.split('_')[1:-1]) if k[0] == 'natural' else re.sub(r'-+[-+]?[0-9.]+f?$', '', n))
def tell(label, base, now):
    c = collections.Counter(); names = collections.defaultdict(list)
    for k, (kind, b) in now.items():
        a = base[k][0]; c[(k[0], a, kind)] += 1
        if a != kind or a == 'SILENT': names[(a, kind)].append((k, b))
    for k, v in sorted(c.items()): say('MOVED', label, k, v)
    for way, xs in sorted(names.items()):
        if way[1] == 'right': continue
        say('FAMILIES', label, way, len(xs), dict(collections.Counter(family(k) for k, _ in xs).most_common(60)))
        for k, b in xs[::max(1, len(xs) // 25)][:25]: say('CASE', label, way, k[1], 'want', round(ALL[k][1]['want'], 5), 'got', b and round(b['v'], 5), 'before', base[k][1] and round(base[k][1]['v'], 5), 'f', b and '%.3g' % b['fuzzy'])
    both = [(base[k][1], b) for k, (kind, b) in now.items() if kind == 'right' and base[k][0] == 'right']
    say('PIECES', label, len(both), 'more', sum(b['pieces'] > a['pieces'] for a, b in both), 'fewer', sum(b['pieces'] < a['pieces'] for a, b in both), 'same volume to the last bit', sum(a['v'] == b['v'] for a, b in both), '%.0f s in' % (time.time() - START))
base = sweep(list(ALL)); say('BASE', dict(collections.Counter((k[0], kind) for k, (kind, _) in base.items())))
tell('on A', base, sweep(list(ALL), 'A'))
t = turned([k for k in ALL if k[0] != 'docs2']); tell('seam turned', base, {k: v for k, v in t.items() if v[0] != 'not a turned part'}); say('NOT TURNED', sum(v[0] == 'not a turned part' for v in t.values()))
tell('on D', base, sweep([k for k in ALL if k[0] == 'natural'], 'D'))
say('SIXTHDONE')
