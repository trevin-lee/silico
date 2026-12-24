#!/usr/bin/env bash
# Builds OndselSolver and the spike with the recipe (target/occt/recipe.env).
# Usage: build.sh <solver checkout> <output binary> [extra flags...]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
# shellcheck disable=SC1091
. "$root/target/occt/recipe.env"
src=$1/OndselSolver
out=$2
shift 2
objects=$out.objects
mkdir -p "$objects"
prefix=$(cd "$(dirname "$SILICO_CXX")/.." && pwd)
export SILICO_CXX SILICO_CXXFLAGS src objects EXTRA="$*"
compile='$SILICO_CXX -std=c++20 -O2 -w $SILICO_CXXFLAGS $EXTRA -I"$src" -c "$1" -o "$objects/$(basename "$1").o"'
jobs=$(getconf _NPROCESSORS_ONLN)
start=$SECONDS
find "$src" -name '*.cpp' | sort | xargs -P "$jobs" -n 1 bash -c "$compile" _
bash -c "$compile" _ "$here/${SPIKE_MAIN:-spike.cpp}"
bash -c "$compile" _ "$here/factorial.cpp"
# shellcheck disable=SC2086
$SILICO_CXX $SILICO_LDFLAGS $EXTRA "$objects"/*.o "$SILICO_LIBM_SHIM" -Wl,-rpath,"$prefix/lib" -L"$prefix/lib" -o "$out"
echo "built $out in $((SECONDS - start)) s, $(find "$objects" -name '*.o' | wc -l) objects, $jobs jobs"
ls -l "$out"
