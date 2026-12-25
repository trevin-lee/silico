# What the decision about a check needs: one-sided features at exact dimensions, the check as it
# would be built (its floor, its false alarms, its time), and how its second run ends.
import collections, glob, json, os, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
SILICO = 'target/release/silico'; D = '/dev/shm/eighth/'; os.makedirs(D, exist_ok=True); START = time.time(); C = collections.Counter
def say(*a): print('EIG', *a, flush=True)
def parse(path):
    marks = {}
    for l in open(path) if os.path.exists(path) else []:
        t = l.split()
        if len(t) < 5 or t[0] not in ('BEGIN', 'AGAIN', 'DONE'): continue
        d = {t[i]: float(t[i + 1]) for i in range(1, len(t) - 1, 2)}; marks.setdefault((d['pid'], d['n']), {})[t[0]] = d
    return marks
def ends(marks): return C('never came back from the second run' if 'AGAIN' not in m else 'never finished after it' if 'DONE' not in m else 'threw' if m['AGAIN']['threw'] else 'not built' if not m['AGAIN']['built'] else 'done' for m in marks.values())
def judged(b): return b['built'] == 0 or b['wrong'] > 0 or b['wrong0'] == 0
def warns(b, floor='whole'):
    if not b['built']: return True
    least = 1e-3 * max(b['v'], b['v0'], 1e-300) if floor == 'whole' else 1e-3 * b['vt'] if floor == 'tool' else 0
    return abs(b['v'] - b['v0']) > max(least, b['slack']) and judged(b)
def check(path):
    n = os.path.basename(path)[:-7]; log = D + n + '.log'
    if os.path.exists(log): os.remove(log)
    r = subprocess.run([SILICO, 'check', '--fresh', '--json', path], capture_output=True, text=True, env=dict(os.environ, SILICO_PROBE='built=' + log)); m = parse(log)
    if os.path.exists(log): os.remove(log)
    return n, set(re.findall(r'"code": ?"([a-z_]+)"', r.stdout)) - {'fingerprint_missing'}, m
def times(name, bs):
    for who, xs in (('all', bs), ('on a wall of no formula', [b for b in bs if b['general']]), ('on one with a seam', [b for b in bs if b['seamed']])):
        if not xs: say('TIME', name, who, 0); continue
        f = sum(b['first_us'] for b in xs); differ = [b for b in xs if b['points_us'] > 0]; p = sorted(b['points_us'] / 1000 for b in differ); q = sorted(b['points_us'] / b['first_us'] for b in differ)
        say('TIME', name, who, len(xs), 'booleans %.0f ms' % (f / 1000), 'repeat %.1f%%' % (100 * sum(b['again_us'] for b in xs) / f), 'volumes %.1f%%' % (100 * sum(b['volumes_us'] for b in xs) / f), 'points %.2f%%' % (100 * sum(b['points_us'] for b in xs) / f), '| asked for', len(differ), 'ms median %.1f most %.1f, median %.1f times the boolean' % (p[len(p) // 2], p[-1], q[len(q) // 2]) if p else '')
# Features round a part aren't all on its seam's side, as the generator draws them. So the two-sided
# ones are run again with the tool turned a quarter and a half turn (exact: corners swapped, not
# rounded), the part and its seam left alone; and with the part's own sketch on a plane 37.7 degrees
# round, which puts the seam where few features are, the tool left alone. The volumes stay as by hand.
def turned(path, by):
    d = json.load(open(path)); n = os.path.basename(path)[:-7]
    if by == 'seam 37.7':
        s = [x for x in d['features'] if x['id'] == 's0000001'][0]; assert s['plane'] == 'xz'
        s['plane'] = {'feature': 'w0000001', 'x': '+x', 'reversed': False}
        d['features'].insert(0, {'id': 'w0000001', 'type': 'plane', 'v': 1, 'name': 'Turned', 'method': {'type': 'angle', 'from': 'xz', 'hinge': 'z', 'angle': 37.7}, 'reversed': False})
    elif by:
        s = [x for x in d['features'] if x['id'] == 's0000002'][0]; assert s['plane'] == 'xy'
        for q in s['points']: x, y = q['x'], q['y']; q['x'], q['y'] = (-y + 0.0, x) if by == 'tool 90' else (-x + 0.0, -y + 0.0)
    out = D + n + '-' + by.replace(' ', '') + '.silico'; json.dump(d, open(out, 'w')); return out
SMOKE = os.environ.get('SMOKE'); total = C()
def study(label, folder, by=''):
    want = json.load(open(folder + '-want.json')); files = sorted(glob.glob(folder + '/*.silico'))
    if SMOKE: files = [f for f in files if re.search(r'/(barrel_slot|barrel_slant135_out_rim|round_6gon_corners_wide_corner0|barrel_rib30_left_wide|cone_half)_', f)]
    def one(f):
        g = turned(f, by) if by else f; _, codes, m = check(g)
        if by: os.remove(g)
        return os.path.basename(f)[:-7], codes, m
    with ThreadPoolExecutor(os.cpu_count()) as pool: rows = list(pool.map(one, files))
    kinds = C(); fam = collections.defaultdict(C); silent = []; good = []; odd = []; hangs = C(); last = []
    for n, codes, m in rows:
        hangs += ends(m); bs = [x['DONE'] for x in m.values() if 'DONE' in x]
        if len(m) != 1: odd.append((n, sorted(codes), len(m)))
        if not bs: kinds['no boolean'] += 1; continue
        b = bs[-1]; last.append(b); w = want[n]['want']; e = abs(b['v'] - w) / max(w, 1e-9 * want[n]['base'])
        kind = 'refused' if codes & {'kernel_failed', 'invalid_result'} else 'right' if e < 1e-6 or (e < 1e-3 and abs(b['v'] - w) <= 3 * b['fuzzy'] * b['area']) else 'small' if e < 1e-3 else 'SILENT'
        t = n.split('_'); part = t[0] if t[0] in ('ball', 'cone', 'cylinder') else 'rounded'; tool = '_'.join(t[1:-2]); tool = re.sub(r'^slant\d+_(in|out)', 'slant', re.sub(r'^rib(?!90)\d+_\w+?_(rim|wide)', r'rib at an angle_\1', re.sub(r'^\d+gon_\w+?_(rim|wide).*', r'polygon_\1', tool)))
        kinds[kind] += 1; fam[(part, tool)][kind] += 1
        # How little a silent result may change its base by: Silico refuses only up to a billionth.
        (silent if kind == 'SILENT' else good if kind != 'refused' else []).append((n, b, w, abs(b['v'] - want[n]['base']) / want[n]['base'], abs(w - want[n]['base']) / want[n]['base']))
    total.update(kinds); square = lambda k: k[1].split('_')[0] in ('tab', 'side', 'quarter', 'half', 'corner', 'slot', 'key', 'keyway', 'halfx', 'block', 'rib90')
    say('KINDS', label, dict(kinds), 'square to the part', dict(sum((v for k, v in fam.items() if square(k)), C())), '%.0f s in' % (time.time() - START)); say('ODD', label, len(odd), odd[:5])
    for k, v in sorted(fam.items()): say('FAMILY', label, k, dict(v))
    for n, b, w, c, _ in silent: say('SILENT', label, n, 'want %.5f got %.5f none %.5f solids %d %d wrong points %d %d general %d changed %.2g' % (w, b['v'], b['v0'], b['solids'], b['solids0'], b['wrong'], b['wrong0'], b['general'], c))
    say('BARELY CHANGED', label, {'%g' % t: ('silent %d' % sum(x[3] <= t for x in silent), 'good %d' % sum(x[3] <= t for x in good), 'by hand %d' % sum(x[4] <= t for x in good + silent)) for t in (1e-8, 1e-7, 1e-6, 1e-5, 1e-4)})
    for floor in ('none', 'whole', 'tool'):
        say('CHECK floor', floor, label, 'caught', sum(warns(x[1], floor) for x in silent), 'of', len(silent), 'on such walls only', sum(warns(x[1], floor) and x[1]['general'] > 0 for x in silent), '| alarms on', len(good), 'good', sum(warns(x[1], floor) for x in good), 'on such walls only', sum(warns(x[1], floor) and x[1]['general'] > 0 for x in good))
    for n, b, w, _, _ in [x for x in good if warns(x[1], 'whole') or warns(x[1], 'tool')][:40]: say('ALARM', label, n, 'want %.5f got %.5f none %.5f wrong points %d %d general %d' % (w, b['v'], b['v0'], b['wrong'], b['wrong0'], b['general']))
    times(label, last); say('SECOND RUN', label, dict(hangs))
    assert not SMOKE or (kinds['right'] > 10 and len(odd) < 5 and last), 'the smoke run found nothing to judge'
study('one-sided', 'probe/natural1')
for by in ('tool 90', 'tool 180', 'seam 37.7'): study(by, 'probe/natural', by)
for f in sorted(glob.glob('tests/oracle/*.silico') + glob.glob('tests/golden/*.silico')):
    n, codes, m = check(f); bs = [x['DONE'] for x in m.values() if 'DONE' in x]
    say('REPO', f, 'booleans', len(m), 'on a wall of no formula', sum(b['general'] > 0 for b in bs), 'with a seam', sum(b['seamed'] > 0 for b in bs), 'warned', [(b['op'], b['v'], b['v0']) for b in bs if warns(b)], dict(ends(m)))
say('EIGHTHPYDONE')
