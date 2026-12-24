#!/usr/bin/env bash
# The prototype with its weights changed: about what a part turns, what a millimetre weighs
# against a radian, and what staying put weighs in a drag. Usage: settle.sh <out dir>
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$1
mkdir -p "$out"
export CARGO_TARGET_DIR=$here/../target/spike/cargo
cargo build --release --quiet --manifest-path "$here/solver/Cargo.toml"
own=$CARGO_TARGET_DIR/release/solver-spike
"$own" write "$out/cases.txt"
SPIKE_FRESH=1 "$own" write "$out/fresh.txt"
one() { # the name, SPIKE_ORIGIN, SPIKE_TURN, SPIKE_STAY
    local start=$SECONDS
    SPIKE_ORIGIN=$2 SPIKE_TURN=$3 SPIKE_STAY=$4 timeout 600 "$own" own "$out/$1" || echo "$1 FAILED"
    SPIKE_FRESH=1 SPIKE_ORIGIN=$2 SPIKE_TURN=$3 SPIKE_STAY=$4 timeout 600 "$own" own "$out/fresh-$1" || echo "fresh-$1 FAILED"
    echo "$1 (origin $2, turn $3, stay $4) in $((SECONDS - start)) s"
}
one as-was 0 0 1e-4
one origin 1 0 1e-4
one turn 0 2 1e-4
one both 1 2 1e-4
for stay in 1e-2 1 1e2 1e4; do
    one "as-was-$stay" 0 0 "$stay"
    one "both-$stay" 1 2 "$stay"
done
(cd "$out" && sha256sum ./*)
names=()
for f in as-was origin turn both as-was-1e-2 both-1e-2 as-was-1 both-1 as-was-1e2 both-1e2 as-was-1e4 both-1e4; do names+=("$f=$out/$f"); done
"$own" judge own="$out/as-was" "${names[@]}" >"$out/judged"
names=()
for f in as-was origin turn both as-was-1e-2 both-1e-2 as-was-1 both-1 as-was-1e2 both-1e2 as-was-1e4 both-1e4; do names+=("$f=$out/fresh-$f"); done
SPIKE_FRESH=1 "$own" judge own="$out/fresh-as-was" "${names[@]}" >"$out/fresh-judged"
grep -c . "$out/judged"
