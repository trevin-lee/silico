#!/usr/bin/env bash
# Why FreeCAD 1.1.3 is right in designs Silico isn't: the tool swept from the other end, the
# base's faces in another order, or the profile plane's own axes.
set -uo pipefail
pixi run occt 2>&1 | tail -1
pixi install -e oracle 2>&1 | tail -1
pixi run -- cargo build --release -p silico-cli -p silico-kernel -p silico-sketch -p silico-render --bins 2>&1 | grep -aE "^error|error:|Finished" | head -40
[ -x target/release/silico ] || { echo BUILD FAILED; exit 1; }
rm -rf probe/drawn probe/natural; python3 probe/draw.py probe/drawn 1500 && python3 probe/natural.py probe/natural
echo SMOKE; SMOKE=1 python3 probe/seventh.py || { echo SMOKE FAILED; exit 1; }
echo WHOLE; python3 probe/seventh.py
echo "ORACLE as it is"; pixi run -- cargo run --release -q -p silico-oracle -- run tests/oracle 2>&1 | tail -4
echo "ORACLE far"; SILICO_PROBE_FAR=1 pixi run -- cargo run --release -q -p silico-oracle -- run tests/oracle 2>&1 | grep -aviE " ok$| agree" | tail -30
for far in "" 1; do for f in tests/oracle/*.silico tests/golden/*.silico; do
  if [ -n "$far" ]; then export SILICO_PROBE_FAR=1; else unset SILICO_PROBE_FAR; fi
  echo "DRIFT far=$far $f $(target/release/silico check --fresh --json "$f" 2>/dev/null | grep -oE '"code": ?"[a-z_]+"' | sort | uniq -c | tr '\n' ' ')"
done; done
echo SEVENTHDONE
