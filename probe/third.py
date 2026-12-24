import copy, glob, json, os, re, subprocess
OUT = '/dev/shm/third/'
def say(*a): print('SAY', *a, flush=True)
def check(path, name):
    log = OUT + 'log'
    if os.path.exists(log): os.remove(log)
    r = subprocess.run(['target/release/silico', 'check', '--fresh', '--json', path], capture_output=True, text=True, env=dict(os.environ, SILICO_PROBE='check=' + log))
    vols = [re.search(r' v (\S+)', l).group(1) for l in open(log)] if os.path.exists(log) else []
    say(name, '| exit', r.returncode, '| boolean volumes', vols, '|', re.sub(r'\s+', ' ', r.stdout)[:1500], r.stderr[:200])
def fmt(src, dst):
    open(dst, 'w').write(open(src).read())
    r = subprocess.run(['target/release/silico', 'fmt', dst], capture_output=True, text=True)
    return r.returncode, (r.stdout + r.stderr)[:300]
for f in sorted(glob.glob('probe/docs2/join-one-above-turn+3.5e-05-L17*.silico') + glob.glob('probe/docs2/join-one-*-L6-D6.silico')
                + glob.glob('probe/docs2/half-barrel-off-5e-05-L12-D12.silico') + glob.glob('probe/docs2/half-barrel-off-1e-04-L30-D30.silico')
                + glob.glob('probe/docs2/half-barrel-off+0e+00-L12-D12.silico')):
    n = os.path.basename(f)[:-7]
    check(f, n)
    dst = OUT + n + '.silico'
    say(n, 'fmt', *fmt(f, dst)); check(dst, n + ' saved')
# A finer walk of the offset for the drawable knob, to find the band it fails in.
base = json.load(open('probe/docs2/half-barrel-off+0e+00-L12-D12.silico'))
for i in range(-20, 21):
    off = i * 5e-6
    d = copy.deepcopy(base)
    block = [x for x in d['features'] if x['id'] == 's0000002'][0]
    for p in block['points']: p['y'] = float('%.6f' % ((0 if abs(p['y']) < 1 else 12) + off)) + 0.0
    path = OUT + 'walk.silico'; json.dump(d, open(path, 'w'))
    log = OUT + 'log'
    if os.path.exists(log): os.remove(log)
    r = subprocess.run(['target/release/silico', 'check', '--fresh', '--json', path], capture_output=True, text=True, env=dict(os.environ, SILICO_PROBE='check=' + log))
    vols = [(re.search(r' v (\S+)', l).group(1), re.search(r' v0 (\S+)', l).group(1)) for l in open(log)] if os.path.exists(log) else []
    say('WALK %+.6f' % off, 'exit', r.returncode, vols, re.findall(r'"code": ?"([a-z_]+)"', r.stdout), (re.findall(r'"message": ?"([^"]*)"', r.stdout) or [''])[0][:120])
