# Where a wrong result is wrong: for each document in probe/where/, swept from each end, how many of the points were asked and how
# many wrong, the first wrong one, and, from Silico's own three shapes in FreeCAD, the wrong material's place.
import glob, json, math, os, subprocess
SILICO = 'target/release/silico'; D = '/dev/shm/where/'; os.makedirs(D, exist_ok=True); todo = []
for f in sorted(glob.glob('probe/where/*.silico')):
    for far in (True, False):
        n = os.path.basename(f)[:-7] + (', FreeCAD\'s end' if far else ', main\'s end'); g = D + '%d' % len(todo); open(g + '.silico', 'w').write(open(f).read()); log = g + '.log'; env = dict(os.environ, SILICO_PROBE='told=' + log, SILICO_DUMP=g)
        if far: env['SILICO_PROBE_FAR'] = '1'
        r = subprocess.run([SILICO, 'check', '--fresh', '--json', g + '.silico'], capture_output=True, text=True, env=env, timeout=900); d = {}
        for l in open(log): t = l.split(); d.update({t[i]: float(t[i + 1]) for i in range(1, len(t) - 1, 2)})
        print('WHERE', n, 'volume', d['v'], 'solids', d['solids'], '| points asked', d.get('few_asked'), 'left out', d.get('few_left'), 'wrong', d.get('few_raw'), 'measured', d.get('few_sure'), 'the first at', [d.get('few_' + a) for a in 'xyz'], "| the result's own", d.get('own_asked'), d.get('own_raw'), d.get('own_sure'), [d.get('own_' + a) for a in 'xyz'], '| new faces', d['new_faces'], '| without the setting', d.get('v0'), '| check', r.returncode, r.stdout[:300].replace('\n', ' '), flush=True); todo.append([n, g])
json.dump(todo, open(D + 'list', 'w')); r = subprocess.run(['bash', 'probe/fc.sh', 'probe/fcwhere.py'], capture_output=True, text=True, env=dict(os.environ, FCA=D + 'list')); print('\n'.join(l for l in (r.stdout + r.stderr).splitlines() if l.startswith('FCW') or 'Error' in l), flush=True)
