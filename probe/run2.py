# Runs every document of docs2 through `silico check` with the probe's log, four at a time,
# and says of each what Silico says, what the last boolean gave with FreeCAD's fuzzy value
# and with none, and whether option C's check would warn.
import json, os, re, subprocess, sys, glob, statistics as st
from concurrent.futures import ThreadPoolExecutor
SILICO = 'target/release/silico'
def booleans(path):
    out = []
    try:
        for l in open(path):
            t = l.split()
            d = {t[i]: float(t[i + 1]) for i in range(2, len(t) - 3, 2)}
            d['op'] = int(t[1]); d['valid'], d['said'] = t[-2], t[-1]
            out.append(d)
    except FileNotFoundError:
        pass
    return out
def warns(b):
    # what the setting can explain: the distance times the area, and the measures' own 1e-9
    return b['said'] != 'ok' or abs(b['v'] - b['v0']) > b['fuzzy'] * b['area'] + 2e-9 * abs(b['v'])
def state(v, solids, valid, want, before, op):
    if v <= 0 or solids == 0: return 'refused:empty'
    if valid != 'ok': return 'refused:invalid'
    if solids > 1: return 'refused:solids'
    if op == 1 and v <= before * (1 + 1e-9): return 'refused:unchanged'
    if op != 1 and v >= before * (1 - 1e-9): return 'refused:unchanged'
    e = abs(v - want) / want
    return 'right' if e < 1e-6 else ('SILENT<=1e-3' if e < 1e-3 else 'SILENT>1e-3')
def one(path):
    name = os.path.basename(path)[:-7]
    log = '/dev/shm/p2/%s.log' % name
    r = subprocess.run([SILICO, 'check', '--fresh', '--json', path], capture_output=True, text=True, env=dict(os.environ, SILICO_PROBE='check=' + log))
    codes = re.findall(r'"code": ?"([a-z_]+)"', r.stdout); msgs = re.findall(r'"message": ?"([^"]*)"', r.stdout)
    return name, r.returncode, codes, msgs, r.stderr[:200], booleans(log)
if __name__ == '__main__':
    os.makedirs('/dev/shm/p2', exist_ok=True)
    want = json.load(open('probe/docs2/want.json'))
    paths = sorted(glob.glob('probe/docs2/*.silico'))
    tally = {}; wrong = []
    with ThreadPoolExecutor(4) as pool:
        for name, code, codes, msgs, err, bs in pool.map(one, paths):
            fam = name.split('-')[0]
            w, _, before = want[name]
            if not bs:
                print('NOBOOLEAN', name, code, codes, msgs[:1], err, flush=True); continue
            b = bs[-1]
            a = state(b['v'], b['solids'], b['valid'], w, before, b['op'])
            n = state(b['v0'], b['solids0'], b['said'], w, before, b['op'])
            c = 'warns' if warns(b) else 'quiet'
            k = (fam, a, 'none:' + n, c, 'check exit %d %s' % (code, ','.join(sorted(set(x for x in codes if x != 'fingerprint_missing')))))
            tally[k] = tally.get(k, 0) + 1
            if a != 'right' or n != 'right' or c == 'warns' or fam == 'join':
                print('DOC', name, '| want %.9g v %.12g v0 %.12g |' % (w, b['v'], b['v0']), a, 'none:' + n, c, '| exit', code, codes, (msgs[0][:160] if msgs else ''), '| nearest %.3g fuzzy %.3g' % (b['nearest'], b['fuzzy']), flush=True)
    for k in sorted(tally): print('TALLY', tally[k], k)
