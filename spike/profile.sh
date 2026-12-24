#!/usr/bin/env bash
# Where OndselSolver's time goes on the lift of 101 parts and on two drags, with its sparse maps and
# with flat rows, and whether they give the same bytes. Run after compare.sh.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
work=$root/target/spike
out=$work/profile
mkdir -p "$out"
"$work/cargo/release/solver-spike" write "$out/cases.txt"
[[ -x $work/cases ]] || { echo "run compare.sh first: it builds the solver"; exit 1; }
one() { # name, patches, case
    SPIKE_ONLY=$3 SPIKE_PATCHES=$2 SPIKE_HELP=63 "$work/cases" "$out/cases.txt" "$out/$1" 0 1
    sha256sum "$out/$1.0" | cut -c1-16
    echo "$1: $(cat "$out/$1.times.0")" | cut -c1-200
}
export SPIKE_PROFILE=1
for name in scissor-101 drag-scissor drag-chain-100; do
    echo "== $name, on its maps"; one "maps-$name" 119 "$name"
    echo "== $name, on flat rows"; one "flat-$name" 247 "$name"
done
