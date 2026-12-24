#!/usr/bin/env bash
# The kernel's and the core's tests, and the stress test, with no fuzzy value at all.
set -uo pipefail
pixi run occt >/dev/null 2>&1
pixi install -e oracle >/dev/null 2>&1
export SILICO_PROBE=none PROPTEST_RNG_SEED=20261021
pixi run -- cargo nextest run -p silico-kernel -p silico-core -p silico-cli --no-fail-fast 2>&1 | grep -E '^ *(FAIL|TIMEOUT|SIGABRT|SIGSEGV|Summary|ABORT)|panicked at|error(\[|:)' | cut -c1-400
STRESS_RUNS=1 pixi run stress 2>&1 | tail -40 | cut -c1-400
# The oracle's reference, written afresh in this throwaway checkout and compared with the
# committed one: how many cases' digests would change.
cp tests/determinism/oracle-reference.json /dev/shm/before.json
SILICO_DETERMINISM_RECORD=1 pixi run -- cargo nextest run -p silico-oracle --test determinism --no-fail-fast 2>&1 | grep -E 'FAIL|Summary|panicked' | cut -c1-300
python3 - <<'P'
import json
a=json.load(open('/dev/shm/before.json')); b=json.load(open('tests/determinism/oracle-reference.json'))
diff={k:[f for f in a[k] if a[k].get(f)!=b.get(k,{}).get(f)] for k in a}
changed={k:v for k,v in diff.items() if v}
print('REFERENCE cases',len(a),'changed',len(changed))
from collections import Counter
print('REFERENCE fields',Counter(f for v in changed.values() for f in v))
for k,v in changed.items():
    if any(f in v for f in ('topology','history')): print('REFERENCE names or counts may move:',k,v)
P
echo NONEDONE
