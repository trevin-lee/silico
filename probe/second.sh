#!/usr/bin/env bash
set -uo pipefail
pixi run occt >/dev/null 2>&1 || { echo OCCT FAILED; exit 1; }
pixi install -e oracle >/dev/null 2>&1
pixi run -- cargo build --release -p silico-cli -p silico-kernel -p silico-sketch -p silico-render --bins 2>&1 | tail -3
python3 probe/run2.py
rm -f /dev/shm/oracle.log
SILICO_PROBE=check=/dev/shm/oracle.log pixi run -- cargo run -q --release -p silico-oracle -- run tests/oracle 2>&1 | tail -5
python3 probe/oracle2.py /dev/shm/oracle.log
# The whole rebuild, plain and with the check, and the part with 400 holes.
for f in tests/oracle/*.silico probe/docs/zz-plate-400-holes.silico; do
  for r in 1 2 3; do
    rm -f /dev/shm/t.log
    s=$(date +%s%N); SILICO_PROBE= target/release/silico check --fresh "$f" >/dev/null 2>&1; e=$(date +%s%N)
    SILICO_PROBE=check=/dev/shm/t.log target/release/silico check --fresh "$f" >/dev/null 2>&1; e2=$(date +%s%N)
    echo "TIME $f plain_ms $(( (e-s)/1000000 )) checked_ms $(( (e2-e)/1000000 )) booleans $(cat /dev/shm/t.log 2>/dev/null | wc -l)"
  done
done
echo SECONDDONE
