#!/usr/bin/env bash
# The checks, side by side, on drawn designs, held-out ones, and models known right.
set -uo pipefail
pixi run occt >/dev/null 2>&1 || { echo OCCT FAILED; exit 1; }
pixi install -e oracle >/dev/null 2>&1
pixi run -- cargo build --release -p silico-cli -p silico-kernel -p silico-sketch -p silico-render --bins 2>&1 | grep -aE "^error|error:|warning: unused|Finished" | head -40
[ -x target/release/silico ] || { echo BUILD FAILED; exit 1; }
mkdir -p /dev/shm/third && python3 probe/draw.py probe/drawn 1500 && python3 probe/natural.py probe/natural
SILICO_PROBE=check=/dev/shm/third/sweep.log pixi run -- cargo run -q --release -p silico-oracle -- sweep --count 500 --seed 20261224 2>&1 | tail -3
python3 probe/fifth.py
bash probe/fc.sh probe/fcdoc.py 2>&1 | grep -aE "^FC|rror" | head -300
( h=$(mktemp -d); sed "/^cd \"\$root\"/,\$d" tests/corpus/run.sh > tests/corpus/fetch-only.sh; bash tests/corpus/fetch-only.sh )
NIST="${XDG_CACHE_HOME:-$HOME/.cache}/silico/corpus/nist" bash probe/fc.sh probe/nist.py 2>&1 | grep -aE "^NIST|rror" | head -200
echo FIFTHSCRIPTDONE
