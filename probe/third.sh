#!/usr/bin/env bash
# The half-buried knob in FreeCAD and in Silico, and the board's join saved by `silico fmt`
# first, so its sketch stores what it solves to.
set -uo pipefail
pixi run occt >/dev/null 2>&1 || { echo OCCT FAILED; exit 1; }
pixi install -e oracle >/dev/null 2>&1
bash probe/fc.sh probe/half.py 2>&1 | grep -aE "HALF|Error|error" | head -120
pixi run -- cargo build --release -p silico-cli -p silico-kernel -p silico-sketch -p silico-render --bins 2>&1 | tail -3
mkdir -p /dev/shm/third
python3 probe/third.py
echo THIRDDONE
