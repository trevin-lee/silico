#!/usr/bin/env bash
# How long each solver takes to say no, by size and by start, each case alone on the machine;
# the lift dragged into its limit, alone; and every case the prototype holds, started halfway to
# where it held it (docs/roadmap/m8-assembly.md, "How soon it says no"). Run in pixi's
# environment after `pixi run occt`. Usage: refusals.sh <out dir>
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work=$here/../target/spike
out=$1
mkdir -p "$out" "$work"
jobs=$(getconf _NPROCESSORS_ONLN)
grep -m1 "model name" /proc/cpuinfo || true
export CARGO_TARGET_DIR=$work/cargo
export SPIKE_ORIGIN=1
cargo build --release --quiet --manifest-path "$here/solver/Cargo.toml"
own=$work/cargo/release/solver-spike
SPIKE_SIZES=1 "$own" write "$out/sizes.txt"
SPIKE_LIMITS=1 "$own" write "$out/limits.txt"
SPIKE_HALF=1 "$own" write "$out/half.txt"
SPIKE_HALF=1 SPIKE_LIMITS=1 "$own" write "$out/half-limits.txt"

src=$work/ondsel
[[ -d $src ]] || git clone --quiet https://github.com/FreeCAD/OndselSolver.git "$src"
git -C "$src" checkout --quiet --force 30e9b64e8bf881d438d4b88834f9ba3674865418
rm -f "$src/OndselSolver/Ladder.h" "$src/OndselSolver/Tally.h"
git -C "$src" apply "$here/ondsel/ladder.patch"
linux=()
[[ $(uname) == Linux ]] && linux=(-rdynamic -ldl)
rm -rf "$work/cases.objects"
SPIKE_MAIN=cases.cpp bash "$here/ondsel/build.sh" "$src" "$work/cases" -DNDEBUG ${linux[@]+"${linux[@]}"}
export SPIKE_PATCHES=759 SPIKE_HELP=383

echo "HALFWAY to where the prototype held it"
for set in half half-limits; do
    seq 0 $((jobs - 1)) | xargs -P "$jobs" -I{} "$work/cases" "$out/$set.txt" "$out/$set-light" {} "$jobs"
    cat $(seq -f "$out/$set-light.%g" 0 $((jobs - 1))) >"$work/one"
    cat $(seq -f "$out/$set-light.times.%g" 0 $((jobs - 1))) >"$work/one.times"
    rm -f "$out/$set-light".*
    mv "$work/one" "$out/$set-light"
    mv "$work/one.times" "$out/$set-light.times"
    grep -c "^refused" "$out/$set-light" || true
done

echo "ALONE: ms, the solve and then each step; and OndselSolver's starts one by one"
alone() { # the case, the set's file, its variable
    env "$3=1" SPIKE_ONLY="$1" "$own" own "$work/mine"
    echo "$round prototype $(cat "$work/mine.times")"
    SPIKE_TRIES=1 SPIKE_ONLY=$1 "$work/cases" "$out/$2" "$work/theirs" 0 1
    echo "$round ondsel $(cat "$work/theirs.times.0") $(sed -n 2p "$work/theirs.0")"
}
for round in 1 2 3 4 5; do
    for c in $(grep "^case" "$out/sizes.txt" | cut -d' ' -f2); do alone "$c" sizes.txt SPIKE_SIZES; done
    alone drag-limit-lift limits.txt SPIKE_LIMITS
done 2>&1 | tee "$out/alone" | cut -c1-300
(cd "$out" && shasum -a 256 ./*)
