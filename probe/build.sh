#!/usr/bin/env bash
# build.sh OUT [SOURCE]: builds probe/SOURCE.cpp (slant) against Silico's OCCT, by its recipe,
# as scripts/stress.sh does.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
occt=$root/target/occt/install
# shellcheck disable=SC1091
. "$root/target/occt/recipe.env"
libs=(TKernel TKMath TKG2d TKG3d TKGeomBase TKGeomAlgo TKBRep TKTopAlgo TKPrim TKBO TKBool TKShHealing)
# shellcheck disable=SC2086
clang++ -std=c++17 -O2 $SILICO_CXXFLAGS $SILICO_LDFLAGS \
  -isystem "$occt/include/opencascade" -I"$root/crates" "$root/probe/${2:-slant}.cpp" -o "$1" \
  -L"$occt/lib" "${libs[@]/#/-l}" -Wl,-rpath,"$occt/lib" -Wl,-rpath,"$CONDA_PREFIX/lib"
