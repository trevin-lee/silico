#!/usr/bin/env bash
# The core's solver and OndselSolver on the same cases (docs/roadmap/m8-assembly.md, decision 7).
# Run in pixi's environment after `pixi run occt`. Usage: compare.sh own|ondsel|all [out dir]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
what=${1:-all}
out=${2:-$root/target/spike/out}
work=$root/target/spike
mkdir -p "$out" "$work"
jobs=8

export CARGO_TARGET_DIR=$work/cargo
cargo build --release --quiet --manifest-path "$here/solver/Cargo.toml"
own=$work/cargo/release/solver-spike
"$own" write "$out/cases.txt"
sha256sum "$out/cases.txt" 2>/dev/null || shasum -a 256 "$out/cases.txt"

if [[ $what != ondsel ]]; then
    "$own" own "$out/own"
    for i in $(seq 2 10); do
        "$own" own "$out/again"
        cmp "$out/own" "$out/again" || echo "RUN $i DIFFERS"
    done
    echo "ten runs compared"
    "$own" proofs
    "$own" judge own="$out/own" >"$out/own.judged"
fi

if [[ $what != own ]]; then
    linux=()
    [[ $(uname) == Linux ]] && linux=(-rdynamic -ldl)
    solver() { # its commit, its patch, the binary
        local src=$work/ondsel
        [[ -d $src ]] || git clone --quiet https://github.com/FreeCAD/OndselSolver.git "$src"
        git -C "$src" checkout --quiet --force "$1"
        rm -f "$src/OndselSolver/Ladder.h" "$src/OndselSolver/Tally.h"
        git -C "$src" apply "$here/ondsel/$2"
        rm -rf "$3.objects"
        SPIKE_MAIN=cases.cpp bash "$here/ondsel/build.sh" "$src" "$3" -DNDEBUG "${linux[@]}"
    }
    solver 30e9b64e8bf881d438d4b88834f9ba3674865418 ladder.patch "$work/cases"
    solver 4be80ee ladder-latest.patch "$work/cases-latest"
    judged=()
    rung() { # name, the solver's patches (Ladder.h), the caller's help (cases.cpp), the binary
        local start=$SECONDS
        rm -f "$out/$1".*
        seq 0 $((jobs - 1)) | SPIKE_PATCHES=$2 SPIKE_HELP=$3 xargs -P "$jobs" -I{} "${4:-$work/cases}" "$out/cases.txt" "$out/$1" {} "$jobs"
        cat $(seq -f "$out/$1.%g" 0 $((jobs - 1))) >"$out/$1"
        cat $(seq -f "$out/$1.times.%g" 0 $((jobs - 1))) >"$out/$1.times"
        judged+=("$1=$out/$1")
        echo "$1 (patches $2, help $3) in $((SECONDS - start)) s"
    }
    rung as-is 0 0
    rung patched 7 0
    rung redo 23 0
    rung ground 23 1
    rung unit 23 7
    rung check 23 15
    rung placed 23 31
    rung answered 119 31
    rung nudged 119 63
    rung flat 247 63
    cmp "$out/nudged" "$out/flat" && echo "the flat rows give the maps' bytes"
    rung faced 247 127
    rung again 247 255
    rung new-as-is 0 0 "$work/cases-latest"
    rung new-again 503 255 "$work/cases-latest"
    "$own" judge own="$out/own" "${judged[@]}" | tee "$out/judged"
fi
(cd "$out" && sha256sum own as-is patched redo ground unit check placed answered nudged flat faced again new-as-is new-again 2>/dev/null || true)
