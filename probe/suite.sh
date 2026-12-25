#!/usr/bin/env bash
# Everything a patch's own pull request would meet, with the corner search at the setting once.
set -uo pipefail
. probe/build-try.sh
pixi install -e oracle >/dev/null 2>&1
export PROPTEST_RNG_SEED=20261021
# The stress test, every case that moves.
sed 's/ | head -12//' third_party/occt/scripts/stress.sh > third_party/occt/scripts/stress-all.sh
for on in "" A; do echo "=== the stress test on '$on'"; SILICO_OCCT_TRY=$on STRESS_RUNS=1 pixi run -- bash third_party/occt/scripts/stress-all.sh 2>&1 | grep -aE "TOTAL|volume abs|brep_bytes|match|agree|differs|rror" | cut -c1-200 | head -60; done
# Silico's tests, golden files and the oracle's reference among them; those that fail are run
# again with nothing on, so one that fails for the probe's own sake is told apart.
SILICO_OCCT_TRY=A pixi run -- cargo nextest run --workspace --no-fail-fast --retries 1 >/dev/shm/suite.log 2>&1; echo "SUITE on A: status $?"
grep -aE "^ +Summary" /dev/shm/suite.log | tail -1
sed -n 's/^ *\(TRY 2 \)\{0,1\}\(FAIL\|TMT\|TIMEOUT\|SIG[A-Z]*\|ABRT\) \[[^]]*\] *([^)]*) *//p' /dev/shm/suite.log | sort -u > /dev/shm/failed; echo "failed on A: $(wc -l < /dev/shm/failed)"; sed 's/^/SUITEFAIL /' /dev/shm/failed | head -100
while read -r binary name; do
  pixi run -- cargo nextest run --workspace --no-fail-fast --retries 0 -E "test(=$name)" >/dev/shm/again.log 2>&1 && echo "ONLYONA $binary $name" || echo "FAILSANYWAY $binary $name"
  SILICO_OCCT_TRY=A pixi run -- cargo nextest run --workspace --no-fail-fast --retries 0 -E "test(=$name)" 2>&1 | grep -aE "panicked at|^ +(left|right):|want|got|differ|assert" | cut -c1-260 | sort -u | head -12 | sed 's/^/    /'
done < <(head -60 /dev/shm/failed)
echo "=== the oracle on A"; SILICO_OCCT_TRY=A pixi run -- cargo run -q -p silico-oracle -- run tests/oracle 2>&1 | grep -E "cases differ|DIFF|status" | head -20
echo "=== the sweep on A"; SILICO_OCCT_TRY=A pixi run -- cargo run -q -p silico-oracle -- sweep --count 500 --seed 20261224 2>&1 | grep -E "cases differ" | head
echo SUITESCRIPTDONE
