#!/usr/bin/env bash
set -euo pipefail
pixi install -e oracle >/dev/null 2>&1
bash probe/fc.sh probe/designs.py
