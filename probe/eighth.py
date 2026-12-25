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
want = json.load(open('probe/natural1-want.json')); files = sorted(glob.glob('probe/natural1/*.silico')); SMOKE = os.environ.get('SMOKE')
if SMOKE: files = [f for f in files if re.search(r'/(barrel_slot|barrel_slant135_out_rim|round_6gon_corners_wide_corner0|cone_half)_', f)]
with ThreadPoolExecutor(os.cpu_count()) as pool: rows = list(pool.map(check, files))
kinds = C(); fam = collections.defaultdict(C); silent = []; good = []; odd = []; hangs = C(); last = []
for n, codes, m in rows:
    hangs += ends(m); bs = [x['DONE'] for x in m.values() if 'DONE' in x]
    if len(m) != 1: odd.append((n, sorted(codes), len(m)))
    if not bs: kinds['no boolean'] += 1; continue
    b = bs[-1]; last.append(b); w = want[n]['want']; e = abs(b['v'] - w) / max(w, 1e-9 * want[n]['base'])
    kind = 'refused' if codes & {'kernel_failed', 'invalid_result'} else 'right' if e < 1e-6 or (e < 1e-3 and abs(b['v'] - w) <= 3 * b['fuzzy'] * b['area']) else 'small' if e < 1e-3 else 'SILENT'
    t = n.split('_'); part = t[0] if t[0] in ('ball', 'cone', 'cylinder') else 'rounded'; tool = '_'.join(t[1:-2]); tool = re.sub(r'^slant\d+_(in|out)', 'slant', re.sub(r'^rib(?!90)\d+_\w+?_(rim|wide)', r'rib at an angle_\1', re.sub(r'^\d+gon_\w+?_(rim|wide).*', r'polygon_\1', tool)))
    kinds[kind] += 1; fam[(part, tool)][kind] += 1
    (silent if kind == 'SILENT' else good if kind != 'refused' else []).append((n, b, w))
say('KINDS one-sided', dict(kinds), '%.0f s in' % (time.time() - START)); say('ODD', len(odd), odd[:5])
for k, v in sorted(fam.items()): say('FAMILY', k, dict(v))
for n, b, w in silent: say('SILENT', n, 'want %.5f got %.5f none %.5f solids %d %d wrong points %d %d general %d' % (w, b['v'], b['v0'], b['solids'], b['solids0'], b['wrong'], b['wrong0'], b['general']))
for floor in ('none', 'whole', 'tool'):
    say('CHECK floor', floor, 'caught', sum(warns(b, floor) for _, b, _ in silent), 'of', len(silent), 'on such walls only', sum(warns(b, floor) and b['general'] > 0 for _, b, _ in silent), '| alarms on', len(good), 'good', sum(warns(b, floor) for _, b, _ in good), 'on such walls only', sum(warns(b, floor) and b['general'] > 0 for _, b, _ in good))
for n, b, w in [x for x in good if warns(x[1], 'whole') or warns(x[1], 'tool')][:40]: say('ALARM', n, 'want %.5f got %.5f none %.5f wrong points %d %d general %d' % (w, b['v'], b['v0'], b['wrong'], b['wrong0'], b['general']))
times('one-sided', last); say('SECOND RUN one-sided', dict(hangs))
for f in sorted(glob.glob('tests/oracle/*.silico') + glob.glob('tests/golden/*.silico')):
    n, codes, m = check(f); bs = [x['DONE'] for x in m.values() if 'DONE' in x]
    say('REPO', f, 'booleans', len(m), 'on a wall of no formula', sum(b['general'] > 0 for b in bs), 'with a seam', sum(b['seamed'] > 0 for b in bs), 'warned', [(b['op'], b['v'], b['v0']) for b in bs if warns(b)], dict(ends(m)))
assert not SMOKE or (kinds['right'] > 20 and len(odd) < 5 and last), 'the smoke run found nothing to judge'
say('EIGHTHPYDONE')
