#!/usr/bin/env bash
set -uo pipefail
. probe/build-try.sh
pixi run -- cargo build --release -p silico-cli -p silico-kernel -p silico-sketch -p silico-render --bins 2>&1 | grep -aE "^error|error:|Finished" | head -40
[ -x target/release/silico ] || { echo BUILD FAILED; exit 1; }
python3 probe/draw.py probe/drawn 1500 && python3 probe/natural.py probe/natural
python3 probe/sixth.py
