#!/usr/bin/env bash
# One run: the FreeCAD scan beside the scratch build, then the documents, then the oracle
# with no fuzzy value against itself with FreeCAD's.
set -uo pipefail
pixi install -e oracle >/dev/null 2>&1
bash probe/fc.sh probe/designs.py > /dev/shm/designs.txt 2>&1 &
scan=$!
bash probe/silico.sh 2>&1 | sed 's/^/S| /'
wait $scan; echo "scan exit $?"
sed 's/^/F| /' /dev/shm/designs.txt
for mode in auto none; do
  export SILICO_PROBE=$mode
  s=$(date +%s)
  pixi run -- cargo run -q --release -p silico-oracle -- run tests/oracle > /dev/shm/oracle-$mode.txt 2>&1
  echo "O| $mode exit $? in $(( $(date +%s) - s )) s"
  sed "s/^/O| $mode | /" /dev/shm/oracle-$mode.txt | cut -c1-600
done
echo RUNDONE
