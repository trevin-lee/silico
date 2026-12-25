#!/usr/bin/env bash
# Real parts, and how the second run ends on the shapes Silico's own hostile tests make.
set -uo pipefail
pixi run occt 2>&1 | tail -1; pixi install -e oracle 2>&1 | tail -1; mkdir -p /dev/shm/ninth
sed "/^cd \"\$root\"/,\$d" tests/corpus/run.sh > tests/corpus/fetch-only.sh; bash tests/corpus/fetch-only.sh
bash probe/fc.sh probe/report.py 2>&1 | grep -a "^REPORT\|Error\|error"
n="${XDG_CACHE_HOME:-$HOME/.cache}/silico/corpus/nist"; ls "$n"/*.stp | wc -l
SMOKE=1 NIST_FILE=$n/nist_ftc_06_asme1_rd.stp timeout 900 bash probe/fc.sh probe/nist2.py > /dev/shm/ninth-smoke 2>&1; grep -c ^NISTROW /dev/shm/ninth-smoke; grep -m3 ^NISTROW /dev/shm/ninth-smoke
[ "$(grep -c ^NISTROW /dev/shm/ninth-smoke)" -ge 10 ] || { tail -30 /dev/shm/ninth-smoke; echo SMOKE FAILED; exit 1; }
ls "$n"/*.stp | xargs -P 4 -I{} bash -c 'o=/dev/shm/ninth/$(basename {}).out; NIST_FILE={} timeout 3300 bash probe/fc.sh probe/nist2.py > "$o" 2>&1; echo "NISTEND $(basename {}) status $? rows $(grep -c ^NISTROW "$o")"; grep -aE "^NIST2" "$o" | head -20; tail -c 300 "$o" | grep -av "^NIST" | tail -2'
python3 - <<'PY'
import collections, glob, json
C = collections.Counter; rows = [json.loads(l[8:]) for f in glob.glob('/dev/shm/ninth/*.out') for l in open(f, errors='replace') if l.startswith('NISTROW ')]
print('NISTALL rows', len(rows), C((r['hard'], r['wall']) for r in rows)); c = C()
for r in rows:
    least = 1e-3 * min(r['part'], r['tool']); differ = abs(r['v'] - r['v0']) > least; how = ('wrong' if r['wrong'] else 'right', 'none wrong' if r['wrong0'] else 'none right', 'differ' if differ else 'same'); c[(r['hard'], r['what'], how)] += 1
    if r['wrong'] or r['wrong0'] or differ: print('NISTODD', json.dumps(r))
for k, v in sorted(c.items(), key=str): print('NISTSUM', k, v)
t = sum(r['t'] for r in rows); print('NISTTIME %.1f s, with none %.1f s, slowest %.1f and %.1f' % (t, sum(r['t0'] for r in rows), max(r['t'] for r in rows), max(r['t0'] for r in rows)) if rows else 'NISTTIME none')
PY
export SILICO_PROBE=built=/dev/shm/ninth/tests.log
pixi run -- cargo nextest run --release -p silico-kernel --no-fail-fast 2>&1 | grep -aE "Summary|FAIL|TIMEOUT|SIG|TMT" | sort | uniq -c | sort -rn | head -40
for seed in 1 2 3 4 5 6; do SILICO_PROBE=built=/dev/shm/ninth/sweep.log pixi run -- cargo run -q --release -p silico-oracle -- sweep --count 500 --seed $seed 2>&1 | tail -1; done
unset SILICO_PROBE
python3 - <<'PY'
src = open('probe/eighth.py').read().split("def check(path)")[0]; exec(src)
for name in ('tests', 'sweep'):
    m = parse('/dev/shm/ninth/%s.log' % name); say('SECOND RUN', name, len(m), dict(ends(m))); bs = [x['DONE'] for x in m.values() if 'DONE' in x]; say('WARNS', name, sum(warns(b) for b in bs), 'on walls of no formula', sum(warns(b) and b['general'] > 0 for b in bs), 'of', sum(b['general'] > 0 for b in bs))
    slow = sorted(((b['again_us'] / 1e6, b['first_us'] / 1e6) for b in bs), reverse=True)[:5]; say('SLOWEST second runs, s, against the first', slow)
    for x in m.values():
        if 'DONE' not in x: say('LOST', name, x.get('BEGIN'))
PY
echo NINTHDONE
