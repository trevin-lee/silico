#!/usr/bin/env bash
set -uo pipefail
pixi run occt 2>&1 | tail -1; pixi install -e oracle 2>&1 | tail -1
pixi run -- cargo build --release -p silico-cli -p silico-kernel -p silico-sketch -p silico-render --bins 2>&1 | grep -aE "^error|error:|Finished" | head -40
[ -x target/release/silico ] || { echo BUILD FAILED; exit 1; }
python3 probe/natural.py probe/natural && python3 probe/natural1.py probe/natural1
echo SMOKE; SMOKE=1 python3 probe/eighth.py || { echo SMOKE FAILED; exit 1; }
echo WHOLE; python3 probe/eighth.py
echo EIGHTHDONE
