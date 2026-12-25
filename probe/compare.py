# The names each design's last solid has, swept as main sweeps it and as this branch does.
import collections, glob, itertools, json, re, sys
want = json.load(open(sys.argv[3])) if len(sys.argv) > 3 else {}
def rows(f):
    for l in open(f):
        try: yield json.loads(l)
        except ValueError: return  # A run cut off by its time limit.
def pairs(a, b):  # Each thread's file holds the same designs in the same order.
    n = len(glob.glob(a + '.*'))
    for t in range(n):
        by = [itertools.groupby(rows('%s.%d' % (p, t)), key=lambda d: d['doc']) for p in (a, b)]
        for (x, ra), (y, rb) in zip(*by): yield x, list(ra), y, list(rb)
def judge(rows, w):
    last = rows[-1]
    if last.get('volume') is None: return 'refused'
    v = w['want']; m = max(v, 1e-9 * w.get('base', v)); e = abs(last['volume'] - v) / m
    b = last['bounds']; fuzzy = 1e-6 * sum((b[1][k] - b[0][k]) ** 2 for k in range(3)) ** .5
    return 'right' if e < 1e-6 or (e < 1e-3 and abs(last['volume'] - v) <= 3 * fuzzy * last['area']) else 'small' if e < 1e-3 else 'SILENT'
def form(n):  # a name's shape: its IDs, box numbers, and what it's of left out
    n = re.sub(r'\b[a-z0-9]{8}\.', '', n); n = re.sub(r'\.(?:[a-z]{2}[0-9]{6})\b', '.id', n); return n
def head(n): return re.sub(r'\b[a-z0-9]{8}\.', '', n).split(' ')[0]
def away(a, b): return max(abs(x - y) for x, y in zip(a, b))
tot = collections.Counter(); byname = collections.Counter(); where = collections.Counter(); turned = collections.Counter(); faced = collections.Counter(); shown = collections.defaultdict(list); swaps = collections.Counter()
hand = []
for doc, ra, other, rb in pairs(sys.argv[1], sys.argv[2]):
    assert doc == other, (doc, other)
    if not want: hand.append((doc, ra, rb))
    w = want.get(doc); kinds = (judge(ra, w), judge(rb, w)) if w else ('hand', 'hand'); tot[kinds] += 1
    if kinds[0] not in ('right', 'hand') or kinds[1] not in ('right', 'hand'): continue
    a, b = ra[-1]['elements'], rb[-1]['elements']; tot['both right'] += 1
    differs = False
    gone, new = sorted(set(a) - set(b)), sorted(set(b) - set(a))
    if gone or new:
        tot['a name only one has'] += 1; differs = True
        st = [n for n in gone + new if not (a.get(n) or b.get(n))['unstable']]
        if st: tot['a stable name only one has'] += 1; shown['only one has'].append((doc, gone[:3], new[:3]))
        for n in st: byname[head(n)] += 1
    moved = []
    for n in a:
        if n not in b: continue
        p, q = a[n]['place'], b[n]['place']
        if not p or not q: continue
        s = max(1.0, *(abs(x) for x in p['at']))
        if away(p['at'], q['at']) > 1e-4 * s or abs(p['size'] - q['size']) > 1e-4 * max(1.0, p['size']):
            moved.append(n)
        else:
            if 'start' in p and away(p['start'], p['end']) > 1e-6:
                if away(p['start'], q['end']) < 1e-4 * s and away(p['end'], q['start']) < 1e-4 * s and away(p['start'], q['start']) > 1e-4 * s: turned[(ra[-1]['type'], head(n))] += 1; tot['edges turned'] += 1
                else: tot['edges as they ran'] += 1; 
            if p.get('axis') and q.get('axis') and sum(x * y for x, y in zip(p['axis'], q['axis'])) < -0.5: turned[(ra[-1]['type'], 'axis of ' + head(n))] += 1
            if p.get('face') != q.get('face') and 'face' in p: faced[head(n)] += 1
    if moved:
        differs = True; tot['a name at another place'] += 1
        stable = [n for n in moved if not a[n]['unstable'] and not b[n]['unstable']]
        if stable:
            tot['a stable name at another place'] += 1; shown['another place'].append((doc, [(n, a[n]['place']['at'], b[n]['place']['at']) for n in stable[:2]]))
        for n in stable: where[head(n)] += 1
        # An end's own name (not a piece's) at another place is what must never be.
        whole = [n for n in stable if not re.search(r'[MGI][0-9]+/[0-9]+', n)]
        if whole: tot['a stable name of a whole element at another place'] += 1; shown['whole'].append((doc, [(n, a[n]['place'], b[n]['place']) for n in whole[:2]]))
    tot['maps differ' if differs else 'maps the same'] += 1
print('TOTAL', {str(k): v for k, v in sorted(tot.items(), key=str)})
print('ONLY ONE HAS', byname.most_common(30)); print('ANOTHER PLACE', where.most_common(30)); print('TURNED', turned.most_common(40)); print('LOWER FACE', faced.most_common(12))
for k, v in shown.items():
    print('SHOWN', k, len(v))
    for x in v[:25]: print('  ', x)
for doc, ra, rb in hand:
    for side, rows in (('main', ra), ('new', rb)):
        for r in rows:
            print('HAND', side, doc, r.get('feature'), {k: r.get(k) for k in ('refused', 'why', 'volume', 'area', 'solids', 'valid', 'plane') if r.get(k) is not None})
            if r is not rows[-1]: continue
            for n, e in sorted((r.get('elements') or {}).items()):
                p = e['place'] or {}
                print('  E', side, doc, e['n'], n, 'UNSTABLE' if e['unstable'] else '', json.dumps(p.get('at')), 'run', json.dumps(p.get('start')), json.dumps(p.get('end')), 'axis', json.dumps(p.get('axis')), 'face', p.get('face'))
