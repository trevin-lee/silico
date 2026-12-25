#!/usr/bin/env bash
# Runs a script in the oracle environment's FreeCAD, in a home of its own.
set -euo pipefail
h=$(mktemp -d)
export HOME=$h FREECAD_USER_HOME=$h XDG_CONFIG_HOME=$h/c XDG_DATA_HOME=$h/d XDG_CACHE_HOME=$h/k QT_QPA_PLATFORM=offscreen
exec .pixi/envs/oracle/bin/freecadcmd "$@"
