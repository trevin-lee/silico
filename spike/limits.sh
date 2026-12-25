#!/usr/bin/env bash
# Limits and held values inside loops, what can't hold at a hundred parts, and the prototype
# with each part turning about its own origin, beside OndselSolver with every help
# (docs/roadmap/m8-assembly.md, decision 7). Run in pixi's environment after `pixi run occt`.
# Usage: limits.sh <out dir>
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work=$here/../target/spike
out=$1
mkdir -p "$out" "$work"
jobs=$(getconf _NPROCESSORS_ONLN)
export CARGO_TARGET_DIR=$work/cargo
cargo build --release --quiet --manifest-path "$here/solver/Cargo.toml"
own=$work/cargo/release/solver-spike
"$own" write "$out/cases.txt"
SPIKE_FRESH=1 "$own" write "$out/fresh.txt"
SPIKE_LIMITS=1 "$own" write "$out/limits.txt"

echo "THE PROTOTYPE, each part about its own origin: ten runs of each set"
export SPIKE_ORIGIN=1
ten() { # the set's name, its variable
    env "$2=1" "$own" own "$out/$1origin"
    for i in $(seq 2 10); do
        env "$2=1" "$own" own "$work/again"
        cmp "$out/$1origin" "$work/again" || echo "$1origin: RUN $i DIFFERS"
    done
    echo "$1origin: ten runs compared"
}
ten "" SPIKE_NONE
ten fresh- SPIKE_FRESH
ten limits- SPIKE_LIMITS
"$own" proofs
SPIKE_ORIGIN=0 SPIKE_LIMITS=1 "$own" own "$out/limits-as-was"
for stay in 1e-3 1e-2 1e-1 1; do
    SPIKE_STAY=$stay "$own" own "$out/origin-$stay"
    SPIKE_STAY=$stay SPIKE_FRESH=1 "$own" own "$out/fresh-origin-$stay"
done

echo "ONDSELSOLVER"
src=$work/ondsel
[[ -d $src ]] || git clone --quiet https://github.com/FreeCAD/OndselSolver.git "$src"
git -C "$src" checkout --quiet --force 30e9b64e8bf881d438d4b88834f9ba3674865418
rm -f "$src/OndselSolver/Ladder.h" "$src/OndselSolver/Tally.h"
git -C "$src" apply "$here/ondsel/ladder.patch"
linux=()
[[ $(uname) == Linux ]] && linux=(-rdynamic -ldl)
rm -rf "$work/cases.objects"
SPIKE_MAIN=cases.cpp bash "$here/ondsel/build.sh" "$src" "$work/cases" -DNDEBUG ${linux[@]+"${linux[@]}"}
rung() { # name, the solver's patches (Ladder.h), the caller's help (cases.cpp), the cases
    local start=$SECONDS
    rm -f "$out/$1".*
    seq 0 $((jobs - 1)) | SPIKE_PATCHES=$2 SPIKE_HELP=$3 xargs -P "$jobs" -I{} "$work/cases" "$out/$4" "$out/$1" {} "$jobs"
    cat $(seq -f "$out/$1.%g" 0 $((jobs - 1))) >"$work/one"
    cat $(seq -f "$out/$1.times.%g" 0 $((jobs - 1))) >"$work/one.times"
    rm -f "$out/$1".*
    mv "$work/one" "$out/$1"
    mv "$work/one.times" "$out/$1.times"
    echo "$1 (patches $2, help $3) in $((SECONDS - start)) s"
}
rung limits-as-is 0 0 limits.txt
rung limits-light 759 383 limits.txt
rung limits-light-2 759 383 limits.txt
cmp "$out/limits-light" "$out/limits-light-2" && echo "limits-light: two runs compared"

# Ten runs of the comparison's own cases, as the prototype has.
rung light 759 383 cases.txt
for i in $(seq 2 10); do
    rung light-again 759 383 cases.txt
    cmp "$out/light" "$out/light-again" || echo "light: RUN $i DIFFERS"
done
rm -f "$out"/light-again*
echo "light: ten runs compared"

# Its drags too, one case at a time, to be judged beside the prototype's from this same run.
drags=$(grep -h -o "^case drag-[^ ]*" "$out/cases.txt" | cut -d' ' -f2)
rm -f "$out/drags-light" "$out/drags-light.times"
for c in $drags; do
    SPIKE_ONLY=$c SPIKE_PATCHES=759 SPIKE_HELP=383 "$work/cases" "$out/cases.txt" "$work/one" 0 1
    cat "$work/one.0" >>"$out/drags-light"
    cat "$work/one.times.0" >>"$out/drags-light.times"
done
SPIKE_PATCHES=759 SPIKE_HELP=383 "$work/cases" "$out/fresh.txt" "$work/one" 0 1
mv "$work/one.0" "$out/fresh-light"
mv "$work/one.times.0" "$out/fresh-light.times"

echo "SIDE BY SIDE, each alone on the machine: ms, the solve and then each step"
beside() { # the case, the set's file, its variable, rounds
    for round in $(seq 1 "$4"); do
        env "$3=1" SPIKE_ONLY="$1" "$own" own "$work/alone"
        echo "$round prototype $(cat "$work/alone.times")"
        SPIKE_ONLY=$1 SPIKE_PATCHES=759 SPIKE_HELP=383 "$work/cases" "$out/$2" "$work/theirs" 0 1
        echo "$round ondsel $(cat "$work/theirs.times.0")"
    done
}
{
    for c in drag-chain-20 drag-chain-50 drag-chain-100 drag-scissor drag-crank scissor-101; do beside "$c" cases.txt SPIKE_NONE 5; done
    for c in size-limit-lift size-lift-short size-lift-pinned size-lift-limited size-chain-short size-chain-slack; do beside "$c" limits.txt SPIKE_LIMITS 1; done
} >"$out/beside"
cut -c1-400 "$out/beside"

echo "JUDGED"
SPIKE_LIMITS=1 "$own" judge own="$out/limits-origin" as-was="$out/limits-as-was" light="$out/limits-light" as-is="$out/limits-as-is" | tee "$out/limits-judged"
names=(light="$out/drags-light")
for stay in 1e-3 1e-2 1e-1 1; do names+=("stay-$stay=$out/origin-$stay"); done
"$own" judge own="$out/origin" "${names[@]}" >"$out/judged"
names=(light="$out/fresh-light")
for stay in 1e-3 1e-2 1e-1 1; do names+=("stay-$stay=$out/fresh-origin-$stay"); done
SPIKE_FRESH=1 "$own" judge own="$out/fresh-origin" "${names[@]}" >"$out/fresh-judged"
grep -h -A6 "^drag-\|^fresh-" "$out/judged" "$out/fresh-judged"
(cd "$out" && shasum -a 256 ./*)
