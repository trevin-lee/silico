# Which element each name names, main's sweep against another: the two solids' elements are paired by
# geometry and by what they touch, never by name, and each name is then followed. `match.py MAIN OTHER
# [WANT] [LABEL]`; writes every rank-less stable name on another element to LABEL.txt.
import collections, glob, json, math, os, re, sys
A, B = sys.argv[1:3]; WANT = json.load(open(sys.argv[3])) if len(sys.argv) > 3 and sys.argv[3] != '-' else {}
LABEL = sys.argv[4] if len(sys.argv) > 4 else 'out'
def rows(f):
    for l in open(f):
        try: yield json.loads(l)
        except ValueError: return
def last_rows(p):
    for t in range(len(glob.glob(p + '.*'))):
        doc, last = None, None
        for r in rows('%s.%d' % (p, t)):
            if doc is not None and r['doc'] != doc: yield last
            doc, last = r['doc'], r
        if last: yield last
def fuzz(r):
    b = r['bounds']; return 1e-6 * math.dist(b[0], b[1])
def judge(r, w):
    if r.get('volume') is None: return 'refused'
    if not w: return 'built'
    v = w['want']; m = max(v, 1e-9 * w.get('base', v)); e = abs(r['volume'] - v) / m
    return 'right' if e < 1e-6 or (e < 1e-3 and abs(r['volume'] - v) <= 3 * fuzz(r) * r['area']) else 'small' if e < 1e-3 else 'SILENT'
class Solid:
    def __init__(s, r):
        s.r = r; s.of = {}; s.geo = {}; s.tight = fuzz(r)
        for n, (e, unstable, geo, also) in r['elements'].items():
            s.of[n] = e; s.geo[e] = geo
        s.names = collections.defaultdict(list)
        for n, e in s.of.items(): s.names[e].append(n)
        s.unstable = {n for n, v in r['elements'].items() if v[1]}
        s.fe = {'Face%d' % (i + 1): {'Edge%d' % e for e in l} for i, l in enumerate(r['face_edges'])}
        s.ev = {'Edge%d' % (i + 1): {'Vertex%d' % v for v in l} for i, l in enumerate(r['edge_vertices'])}
        s.ef = collections.defaultdict(set); s.ve = collections.defaultdict(set)
        for f, l in s.fe.items():
            for e in l: s.ef[e].add(f)
        for e, l in s.ev.items():
            for v in l: s.ve[v].add(e)
    def all(s, k): return [e for e in s.geo if e.startswith(k) and s.geo[e]]
def kind(e): return re.match('[A-Za-z]+', e).group()
def curve(c): return c if isinstance(c, str) else next(iter(c))
def near(p, q, t): return math.dist(p, q) <= t
def line_same(a, b, t):  # the same axis, whichever way it points
    (o, d), (p, e) = (list(x.values()) if isinstance(x, dict) else x for x in (a, b))
    if abs(abs(sum(x * y for x, y in zip(d, e))) - 1) > 1e-9: return False
    w = [x - y for x, y in zip(p, o)]; k = sum(x * y for x, y in zip(w, d))
    return math.hypot(*(x - k * y for x, y in zip(w, d))) <= t
def best(cands):  # one candidate, or the closest by far
    cands = sorted(cands)
    if not cands: return None
    if len(cands) == 1 or cands[0][0] * 10 + 1e-12 < cands[1][0]: return cands[0][1]
    return 'several'
def pair(x, y):
    """Each element of x to its element of y, or None, or 'several'."""
    T = 3 * max(x.tight, y.tight); m = {}
    for v in x.all('Vertex'):
        p = x.geo[v][1]; m[v] = best([(math.dist(p, y.geo[w][1]), w) for w in y.all('Vertex') if near(p, y.geo[w][1], T)])
    faces = y.all('Face')
    for f in x.all('Face'):
        a, c, s = x.geo[f]; got = []
        for g in faces:
            b, d, u = y.geo[g]
            if curve(s) == curve(u) and abs(a - b) <= 1e-4 * max(a, b) + 40 * T * math.sqrt(max(a, b)) and near(c, d, 40 * T + 1e-4 * math.sqrt(max(a, b))): got.append((math.dist(c, d) + abs(a - b) / math.sqrt(max(a, b, 1e-12)), g))
        m[f] = best(got)
    def ends(z, e): return z.geo[e][2], z.geo[e][3]
    for e in x.all('Edge'):
        l, mid, s, t, c = x.geo[e]; got = []; closed = near(s, t, 1e-9) and l > 0
        for g in y.all('Edge'):
            l2, mid2, s2, t2, c2 = y.geo[g]
            if curve(c) != curve(c2) and 'ircle' in curve(c) + curve(c2): continue
            if closed != (near(s2, t2, 1e-9) and l2 > 0) or abs(l - l2) > 1e-4 * max(l, l2) + 4 * T: continue
            if closed:
                k, k2 = (v if isinstance(v, str) else next(iter(v.values())) for v in (c, c2))
                if isinstance(k, dict) and isinstance(k2, dict) and 'axis' in k:
                    if line_same(k['axis'], k2['axis'], 4 * T) and near(list(k['axis'].values())[0], list(k2['axis'].values())[0], 4 * T): got.append((abs(l - l2), g))
                    continue
                # Another closed curve: by the faces it lies between.
                if {m.get(f) for f in x.ef[e]} == y.ef[g]: got.append((abs(l - l2), g))
                continue
            d = min(math.dist(s, s2) + math.dist(t, t2), math.dist(s, t2) + math.dist(t, s2))
            if d > 8 * T: continue
            if near(mid, mid2, 8 * T + 1e-3 * l) or {m.get(f) for f in x.ef[e]} == y.ef[g] and None not in {m.get(f) for f in x.ef[e]}: got.append((d + abs(l - l2) + 1e-3 * min(math.dist(mid, mid2), l), g))
        m[e] = best(got)
    return m
def split_top(s):
    out, depth, cur = [], 0, ''
    for ch in s:
        depth += (ch == '(') - (ch == ')')
        if ch == ',' and depth == 0: out.append(cur.strip()); cur = ''
        else: cur += ch
    return out + [cur.strip()]
def ranks(n):  # (the name without its own places, its places, size)
    m = re.match(r'([a-z0-9]{8}\.[a-z_0-9]+\.[A-Za-z]+)\((.*)\)(~\d+)?$', n)
    if not m: return n, (), 0
    parts, places, size = [], [], 0
    for p in split_top(m.group(2)):
        q = re.match(r'([A-Z]+)(\d+)/(\d+)( .*|$)', p)
        if q: parts.append(q.group(1) + q.group(4)); places.append(int(q.group(2))); size = int(q.group(3))
        else: parts.append(p)
    return '%s(%s)%s' % (m.group(1), ', '.join(parts), m.group(3) or ''), tuple(places), size
def what(t):  # what a source is
    t = re.sub(r'^U |^L ', '', t)
    if re.match(r'[a-z0-9]{8}\.(pad|pocket)\.Edge\(G [a-z0-9]{8}\.sketch\.Vertex', t): return 'side edge'
    if re.match(r'[a-z0-9]{8}\.(pad|pocket)\.Face\(G [a-z0-9]{8}\.sketch\.Edge', t): return 'wall'
    if re.match(r'[a-z0-9]{8}\.(pad|pocket)\.Face\([MG] [a-z0-9]{8}\.sketch\.Face', t): return 'end'
    if re.match(r'[a-z0-9]{8}\.(pad|pocket)\.Edge\([MG] [a-z0-9]{8}\.sketch\.Edge', t): return 'end edge'
    k = re.match(r'[a-z0-9]{8}\.([a-z_0-9]+)\.([A-Za-z]+)', t)
    if not k: return '?'
    if k.group(1) in ('pad', 'pocket'): return 'made ' + k.group(2).lower() + ('' if '/' not in t else ' piece')
    return "base's " + k.group(2).lower() + ('' if '/' not in t else ' piece')
def shape(n):
    g, p, size = ranks(n); m = re.match(r'[a-z0-9]{8}\.([a-z_0-9]+)\.([A-Za-z]+)\((.*)\)(~\d+)?$', g)
    if not m: return re.sub(r'[a-z0-9]{8}\.', '', g)
    return '%s.%s(%s)' % (m.group(1), m.group(2), ', '.join(q.split(' ')[0] + ' ' + what(q.split(' ', 1)[-1]) for q in split_top(m.group(3))))
def perm(xs):  # the pairs (main's places, the other's places, size)
    if all(a == b for a, b, _ in xs): return 'same'
    if all(b == tuple(k + 1 - i for i in a) for a, b, k in xs): return 'turned round'
    n = len(xs[0][0])
    each = ['same' if all(a[i] == b[i] for a, b, _ in xs) else 'turned' if all(b[i] == k + 1 - a[i] for a, b, k in xs) else 'mixed' for i in range(n)]
    return 'mixed' if 'mixed' in each and n == 1 else '/'.join(each)
verdict = collections.Counter(); tot = collections.Counter(); groups = collections.defaultdict(collections.Counter); fate = collections.defaultdict(collections.Counter); less = []; missing = collections.Counter(); examples = {}
designs = collections.Counter()
other = {}
for ra, rb in zip(last_rows(A), last_rows(B)):
    assert ra['doc'] == rb['doc'], (ra['doc'], rb['doc'])
    doc = ra['doc']; w = WANT.get(doc); v = judge(ra, w), judge(rb, w); verdict[v] += 1
    if any(k not in ('right', 'built') for k in v): continue
    if not w and (abs(ra['volume'] - rb['volume']) > 1e-6 * max(ra['volume'], 1) + 3 * fuzz(ra) * ra['area'] or not ra['valid'] or not rb['valid']): verdict['built, but not alike'] += 1; continue
    x, y = Solid(ra), Solid(rb); m = pair(x, y); back = pair(y, x); tot['designs'] += 1
    counts = {k: (len(x.all(k)), len(y.all(k))) for k in ('Face', 'Edge', 'Vertex')}
    if any(p != q for p, q in counts.values()): tot['designs whose counts differ'] += 1
    bad = set(); by = collections.defaultdict(list)
    for n, e in x.of.items():
        if not x.geo.get(e): continue
        st = n not in x.unstable; k = kind(e); r = bool(re.search(r'\d+/\d+', n)); tag = ('ranked' if r else 'no rank') if st else 'unstable'
        if n not in y.of:
            f = 'gone'
            if st: missing[(tag, 'only main has', shape(n))] += 1
        else:
            to = y.of[n]; g = m[e]
            if g == to: f = 'the same element'
            elif g == 'several': f = 'which one is not clear'
            elif g is None and back.get(to) is None:
                f = 'neither is in the other solid'
            elif g is None or back.get(to) is None: f = 'one is not in the other solid'
            else: f = 'ANOTHER ELEMENT'
        fate[(tag, k)][f] += 1
        if st and f not in ('the same element',): bad.add((tag, f))
        if st and not r and f not in ('the same element', 'gone'):
            to = y.of[n]; p, q = x.geo[e], y.geo[to]
            less.append(dict(doc=doc, name=n, fate=f, kind=k, shape=shape(n), main=p, other=q, apart=math.dist(p[1], q[1]), fuzzy=x.tight, now=[z for z in y.names.get(m[e], [])] if m[e] not in (None, 'several') else m[e], was=x.names.get(back.get(to), []) if back.get(to) not in (None, 'several') else back.get(to), faces=[sorted(x.names[z][0] for z in x.ef[e]), sorted(y.names[z][0] for z in y.ef[to])] if k == 'Edge' else [sorted(x.names[z][0] for z in x.ve[e]), sorted(y.names[z][0] for z in y.ve[to])] if k == 'Vertex' else []))
        g, places, size = ranks(n)
        if places and st: by[g].append((n, e, places, size))
    for n, e in y.of.items():
        if n not in x.of and n not in y.unstable and y.geo.get(e):
            tag = 'ranked' if re.search(r'\d+/\d+', n) else 'no rank'; missing[(tag, 'only the other has', shape(n))] += 1; bad.add((tag, 'new'))
    for g, l in by.items():
        got = []
        for n, e, places, size in l:
            z = m[e]
            if z in (None, 'several') : got = None; break
            q = [ranks(o) for o in y.names[z] if ranks(o)[0] == g]
            if not q: got = None; break
            got.append((places, q[0][1], size))
        p = 'pieces differ' if got is None or len(l) != l[0][3] else perm(got); groups[(shape(l[0][0]), l[0][3])][p] += 1
        examples.setdefault((shape(l[0][0]), l[0][3], p), (doc, g))
    for t in {t for t, _ in bad}: designs['a stable name, ' + t + ', not on its element'] += 1
    for t, f in bad: designs['a stable name, %s, %s' % (t, f)] += 1
    designs['every stable name on its element' if not bad else 'not every one'] += 1
print('MATCH', LABEL); print('VERDICTS', {str(k): v for k, v in verdict.items()}); print('TOTAL', dict(tot))
for k, v in sorted(designs.items()): print('DESIGNS', v, k)
for k, v in sorted(fate.items()): print('NAMES', k, dict(v))
for k, v in sorted(groups.items(), key=lambda t: -sum(t[1].values()))[:60]: print('GROUP', k, dict(v))
for k, v in missing.most_common(30): print('MISSING', v, k)
c = collections.Counter((l['fate'], l['kind'], l['shape'], 'within the fuzzy value' if l['apart'] <= 3 * l['fuzzy'] else 'within 100 of it' if l['apart'] <= 100 * l['fuzzy'] else 'further') for l in less)
print('NO RANK', len(less), 'in', len({l['doc'] for l in less}), 'designs')
for k, v in c.most_common(60): print('  ', v, k)
for k, v in sorted(examples.items(), key=str)[:80]: print('EXAMPLE', k, v)
with open(LABEL + '-no-rank.jsonl', 'w') as f:
    for l in less: f.write(json.dumps(l) + '\n')
