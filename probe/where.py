# Where a wrong result is wrong: for each document in probe/where/, how many of the points were asked and how
# many wrong, the first wrong one, and, from Silico's own three shapes in FreeCAD, the wrong material's place.
import glob, json, math, os, subprocess
SILICO = 'target/release/silico'; D = '/dev/shm/where/'; os.makedirs(D, exist_ok=True); todo = []
for f in sorted(glob.glob('probe/where/*.silico')):
    n = os.path.basename(f)[:-7]; g = D + n; open(g + '.silico', 'w').write(open(f).read()); log = g + '.log'
    subprocess.run([SILICO, 'check', '--fresh', '--json', g + '.silico'], capture_output=True, env=dict(os.environ, SILICO_PROBE='told=' + log, SILICO_PROBE_FAR='1', SILICO_DUMP=g), timeout=900); d = {}
    for l in open(log): t = l.split(); d.update({t[i]: float(t[i + 1]) for i in range(1, len(t) - 1, 2)})
    print('WHERE', n, 'volume', d['v'], 'solids', d['solids'], '| points asked', d.get('few_asked'), 'left out', d.get('few_left'), 'wrong', d.get('few_raw'), 'measured', d.get('few_sure'), 'the first at', [d.get('few_' + a) for a in 'xyz'], 'at %.2f degrees' % math.degrees(math.atan2(d['few_y'], d['few_x'])), "| the result's own", d.get('own_asked'), d.get('own_raw'), d.get('own_sure'), [d.get('own_' + a) for a in 'xyz'], '| new faces', d['new_faces'], '| without the setting', d.get('v0'), flush=True); todo.append([n, g])
json.dump(todo, open(D + 'list', 'w')); r = subprocess.run(['bash', 'probe/fc.sh', 'probe/fcwhere.py'], capture_output=True, text=True, env=dict(os.environ, FCA=D + 'list')); print('\n'.join(l for l in (r.stdout + r.stderr).splitlines() if l.startswith('FCW') or 'Error' in l), flush=True)
