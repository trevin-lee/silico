#!/usr/bin/env bash
# The scratch kernel: every boolean of the documents repeated with no fuzzy value, logged.
set -uo pipefail
pixi run occt >/dev/null 2>&1 || { echo OCCT FAILED; exit 1; }
pixi run -- cargo build --release -p silico-cli -p silico-kernel -p silico-sketch -p silico-render --bins 2>&1 | tail -3
export PATH=$PWD/target/release:$PATH
which silico; ls target/release | head -40
export SILICO_PROBE=check
for f in probe/docs/*.silico; do
  : > /dev/shm/silico-probe.log
  out=$(silico check --fresh --json "$f" 2>/dev/null); st=$?
  echo "DOC $(basename "$f" .silico) exit $st $(printf '%s' "$out" | tr -d '\n' | cut -c1-300)"
  sed 's/^/  /' /dev/shm/silico-probe.log
done
for f in tests/oracle/*.silico tests/golden/*.silico; do
  : > /dev/shm/silico-probe.log
  s=$(date +%s%N); SILICO_PROBE= silico check --fresh "$f" >/dev/null 2>&1; e=$(date +%s%N)
  s2=$(date +%s%N); silico check --fresh "$f" >/dev/null 2>&1; e2=$(date +%s%N)
  echo "CORPUS $f plain_ms $(( (e-s)/1000000 )) checked_ms $(( (e2-s2)/1000000 )) booleans $(wc -l < /dev/shm/silico-probe.log)"
  sed "s|^|  $(basename $f) |" /dev/shm/silico-probe.log
done
echo ALLDONE
