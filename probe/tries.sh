#!/usr/bin/env bash
# Tries changes inside OCCT, each switched on by a letter of SILICO_OCCT_TRY, on one build:
#   A  a wall's edge is searched for the other surface at the setting once, not twice (IntStart_SearchOnBoundaries)
#   B  a curved section edge is taken for an existing one at the setting once, not twice (IsExistingPaveBlock)
#   C  no face is moved to a crossing of its seam (PerformFF)
#   D  the curves where a curved face crosses another are worked out with no setting (PerformFF)
#   E  a corner is taken to lie on such a curve at the setting once, not twice (IsVertexOnLine)
#   F  a wall's corner is taken for a crossing within 1e-7, not within the setting (FindVertex)
#   G  no edge is forced onto a face at twice its corners' tolerance (ForceInterfEF)
set -uo pipefail
for p in $(cat third_party/occt/series); do sed -n 's/^+++ b/changed /p' "third_party/occt/patches/$p"; done
cp probe/occt-try.patch third_party/occt/patches/0099-probe-try.patch && echo 0099-probe-try.patch >> third_party/occt/series
time pixi run occt 2>&1 | tail -15
grep -c silico_try target/occt/src/src/BOPAlgo/BOPAlgo_PaveFiller_6.cxx || { echo NOT PATCHED; exit 1; }
pixi run -- cargo build --release -p silico-cli -p silico-kernel -p silico-sketch -p silico-render --bins 2>&1 | grep -aE "^error|error:|Finished" | head -40
[ -x target/release/silico ] || { echo BUILD FAILED; exit 1; }
python3 probe/draw.py probe/drawn 1500 && python3 probe/natural.py probe/natural
python3 probe/tries.py
pixi install -e oracle >/dev/null 2>&1
echo "=== the stress test, nothing switched on"; STRESS_RUNS=1 pixi run -- bash third_party/occt/scripts/stress.sh 2>&1 | tail -15
while read -r letters; do
  echo "=== the stress test on $letters"; SILICO_OCCT_TRY=$letters STRESS_RUNS=1 pixi run -- bash third_party/occt/scripts/stress.sh 2>&1 | tail -20
  echo "=== the oracle on $letters"; SILICO_OCCT_TRY=$letters pixi run -- cargo run -q --release -p silico-oracle -- run tests/oracle > "/dev/shm/oracle-$letters.txt" 2>&1; echo "status $?"; grep -ciE "ok|agree" "/dev/shm/oracle-$letters.txt"; grep -iE "differ|fail|mismatch|error|disagree" "/dev/shm/oracle-$letters.txt" | head -40; tail -5 "/dev/shm/oracle-$letters.txt"
  echo "=== the sweep on $letters"; SILICO_OCCT_TRY=$letters pixi run -- cargo run -q --release -p silico-oracle -- sweep --count 500 --seed 20261224 2>&1 | tail -6
done < /dev/shm/tries/best
echo TRIESSCRIPTDONE
