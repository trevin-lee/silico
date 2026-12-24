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
    src=$work/ondsel
    if [[ ! -d $src ]]; then
        git clone --quiet https://github.com/FreeCAD/OndselSolver.git "$src"
        git -C "$src" checkout --quiet 30e9b64e8bf881d438d4b88834f9ba3674865418
    fi
    git -C "$src" checkout --quiet --force 30e9b64e8bf881d438d4b88834f9ba3674865418
    rm -f "$src/OndselSolver/Ladder.h"
    git -C "$src" apply "$here/ondsel/ladder.patch"
    if [[ ! -x $work/cases || $here/ondsel/cases.cpp -nt $work/cases || $here/ondsel/ladder.patch -nt $work/cases ]]; then
        SPIKE_MAIN=cases.cpp bash "$here/ondsel/build.sh" "$src" "$work/cases" -DNDEBUG
    fi
    judged=()
    rung() { # name, the solver's patches, the caller's help
        local start=$SECONDS
        rm -f "$out/$1".*
        seq 0 $((jobs - 1)) | SPIKE_PATCHES=$2 SPIKE_HELP=$3 xargs -P "$jobs" -I{} "$work/cases" "$out/cases.txt" "$out/$1" {} "$jobs"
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
    "$own" judge own="$out/own" >"$out/own.judged"
fi

if [[ $what != own ]]; then
    src=$work/ondsel
    if [[ ! -d $src ]]; then
        git clone --quiet https://github.com/FreeCAD/OndselSolver.git "$src"
        git -C "$src" checkout --quiet 30e9b64e8bf881d438d4b88834f9ba3674865418
    fi
    git -C "$src" checkout --quiet --force 30e9b64e8bf881d438d4b88834f9ba3674865418
    rm -f "$src/OndselSolver/Ladder.h"
    git -C "$src" apply "$here/ondsel/ladder.patch"
    if [[ ! -x $work/cases || $here/ondsel/cases.cpp -nt $work/cases || $here/ondsel/ladder.patch -nt $work/cases ]]; then
        SPIKE_MAIN=cases.cpp bash "$here/ondsel/build.sh" "$src" "$work/cases" -DNDEBUG
    fi
    judged=()
    rung() { # name, the solver's patches, the caller's help
        local start=$SECONDS
        rm -f "$out/$1".*
        seq 0 $((jobs - 1)) | SPIKE_PATCHES=$2 SPIKE_HELP=$3 xargs -P "$jobs" -I{} "$work/cases" "$out/cases.txt" "$out/$1" {} "$jobs"
        cat $(seq -f "$out/$1.%g" 0 $((jobs - 1))) >"$out/$1"
        cat $(seq -f "$out/$1.times.%g" 0 $((jobs - 1))) >"$out/$1.times"
        judged+=("$1=$out/$1")
        echo "$1 (patches $2, help $3) in $((SECONDS - start)) s"
    }
    rung as-is 0 0
    rung patched 7 0
    rung converge 15 0
    rung redo 31 0
    rung ground 31 1
    rung check 31 13
    rung unit 31 15
    rung placed 31 31
    "$own" judge own="$out/own" "${judged[@]}" | tee "$out/judged"
fi
(cd "$out" && sha256sum own as-is patched redo ground unit check placed 2>/dev/null || true)
