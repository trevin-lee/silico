#!/usr/bin/env bash
# OndselSolver's own tests, with and without the spike's patches (docs/roadmap/m8-assembly.md,
# decision 7). Each of them ends in EXPECT_TRUE(true), so it passes if nothing throws; and a
# simulation that stops is caught before the test sees it. So what each worked out is kept too,
# every pose of every step, and compared byte for byte.
# Run in pixi's environment after `pixi run occt`. Usage: own-tests.sh [out dir]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
work=$root/target/spike
out=${1:-$work/own-tests}
rm -rf "$out"
mkdir -p "$out" "$work"
# shellcheck disable=SC1091
. "$root/target/occt/recipe.env"

gtest=$work/googletest
if [[ ! -d $gtest ]]; then
    git clone --quiet https://github.com/google/googletest.git "$gtest"
    # The commit OndselSolver's own tests/CMakeLists.txt names.
    git -C "$gtest" checkout --quiet 03597a01ee50ed33e9dfd640b249b4be3799d395
fi

build() { # the commit, the patch or none, the binary
    local src=$3.src
    rm -rf "$src" "$3.objects"
    git clone --quiet https://github.com/FreeCAD/OndselSolver.git "$src"
    git -C "$src" checkout --quiet "$1"
    [[ $2 == none ]] || git -C "$src" apply "$here/$2"
    perl -0pi -e '
        s/using namespace MbD;\n/using namespace MbD;\n\n
static void keep(ASMTAssembly* a, const std::string& how, bool whole)
{
    static int runs = 0;
    const char* dir = std::getenv("SPIKE_KEEP");
    if (!dir) return;
    FILE* f = std::fopen((std::string(dir) + "\/poses").c_str(), "a");
    std::fprintf(f, "%s\\n", how.c_str());
    for (auto& part : *a->parts) {
        for (size_t i = 0; i < 3; i++) std::fprintf(f, "%a ", part->position3D->at(i));
        for (size_t i = 0; i < 3; i++)
            for (size_t j = 0; j < 3; j++) std::fprintf(f, "%a ", part->rotationMatrix->at(i)->at(j));
        std::fprintf(f, "\\n");
    }
    std::fclose(f);
    if (whole) a->outputFile(std::string(dir) + "\/run" + std::to_string(runs++));
}
/ or die "no namespace";
        s/(        mbdSystem->runKINEMATIC\(mbdSystem\);\n    \}\n    catch \(const SimulationStoppingError& ex\) \{\n)    \}/$1        keep(this, std::string("stopped: ") + ex.what(), true);\n        return;\n    }\n    keep(this, "ran", true);/ or die "no run";
        s/(        runDragStep\(dragParts\);\n)(    \}\n    assert\(readStringOffTop\(lines\) == "runPostDrag"\);)/$1        keep(this, "dragged", false);\n$2/ or die "no drag";
        s/^/#include <cstdio>\n#include <cstdlib>\n/;
    ' "$src/OndselSolver/ASMTAssembly.cpp"
    mkdir -p "$3.objects"
    for f in gtest-all gtest_main; do
        # shellcheck disable=SC2086
        $SILICO_CXX -std=c++20 -O2 -w $SILICO_CXXFLAGS -DGTEST_HAS_PTHREAD=0 -I"$gtest/googletest/include" -I"$gtest/googletest" \
            -c "$gtest/googletest/src/$f.cc" -o "$3.objects/$f.cc.o"
    done
    # Its asserts are left in: at both versions the reader takes lines off inside them.
    SPIKE_MAIN=$(realpath --relative-to="$here" "$src/tests/test.cpp") bash "$here/build.sh" "$src" "$3" \
        -DGTEST_HAS_PTHREAD=0 -I"$gtest/googletest/include" "-DTEST_DATA_PATH=\"$src/testapp\""
}
pin=30e9b64e8bf881d438d4b88834f9ba3674865418
latest=4be80ee
build $pin none "$work/tests-pin"
build $pin ladder.patch "$work/tests-pin-patched"
build $latest none "$work/tests-latest"
build $latest ladder-latest.patch "$work/tests-latest-patched"

one() { # the variant, the binary, the patches, the test
    local dir=$out/$1/${4#*.} start end code=0
    mkdir -p "$dir"
    cd "$dir"
    start=$(date +%s%N)
    SPIKE_KEEP=$dir SPIKE_PATCHES=$3 timeout 1500 "$2" --gtest_filter="$4" >said 2>&1 || code=$?
    end=$(date +%s%N)
    echo "$code" >exit
    echo $(((end - start) / 1000000)) >ms
    # Its own clock, and where it runs, aren't answers.
    sed -i -E 's/\([0-9]+ ms( total)?\)//; s/^.*FileName = .*$//' said
}
export -f one
export out
tests() { # the variant, the binary, the patches
    "$2" --gtest_list_tests | sed -n 's/^  \([A-Za-z0-9_]*\).*/OndselSolver.\1/p' >"$out/$1.list"
    xargs -P 6 -I{} bash -c 'one "$@"' _ "$1" "$2" "$3" {} <"$out/$1.list"
}
told() { # the variant it's held to, the variant
    local t same=0 differ=() passed=0 failed=() n=0
    for t in $(sed 's/.*\.//' "$out/$2.list"); do
        n=$((n + 1))
        if [[ $(cat "$out/$2/$t/exit") == 0 ]]; then passed=$((passed + 1)); else failed+=("$t:$(cat "$out/$2/$t/exit")"); fi
        if diff -r -q -x ms "$out/$1/$t" "$out/$2/$t" >/dev/null; then same=$((same + 1)); else differ+=("$t"); fi
    done
    echo "$2: $passed of $n pass (failed: ${failed[*]:-none}); $same the same as $1 to the byte (differ: ${differ[*]:-none})"
}
tests pin "$work/tests-pin" 0
tests pin-again "$work/tests-pin" 0
tests pin-off "$work/tests-pin-patched" 0
tests pin-flat "$work/tests-pin-patched" 128
tests pin-rest "$work/tests-pin-patched" 631
tests pin-all "$work/tests-pin-patched" 759
tests latest "$work/tests-latest" 0
tests latest-off "$work/tests-latest-patched" 0
tests latest-flat "$work/tests-latest-patched" 128
tests latest-rest "$work/tests-latest-patched" 887
tests latest-all "$work/tests-latest-patched" 1015
for v in pin pin-again pin-off pin-flat pin-rest pin-all; do told pin $v; done
told pin-rest pin-all
for v in latest latest-off latest-flat latest-rest latest-all; do told latest $v; done
told latest-rest latest-all
echo "TEST pin-off ms, pin-flat ms, latest-off ms, latest-flat ms, runs that stopped, poses kept"
while read -r t; do
    t=${t#*.}
    ms() { cat "$out/$1/$t/ms" 2>/dev/null || echo -; }
    echo "$t $(ms pin-off) $(ms pin-flat) $(ms latest-off) $(ms latest-flat)" \
        "$(cat "$out/pin/$t/poses" 2>/dev/null | grep -c '^stopped' || true)" \
        "$(cat "$out/pin/$t/poses" 2>/dev/null | grep -c '^0x\|^-0x' || true)" \
        "$(cat "$out/pin/$t"/run* 2>/dev/null | wc -c)"
done <"$out/latest.list"

# The flat rows alone, on what the comparison asks as FreeCAD asks it: every other patch off.
export CARGO_TARGET_DIR=$work/cargo
cargo build --release --quiet --manifest-path "$root/spike/solver/Cargo.toml"
"$work/cargo/release/solver-spike" write "$out/cases.txt"
SPIKE_FRESH=1 "$work/cargo/release/solver-spike" write "$out/fresh.txt"
alone() { # the version
    SPIKE_MAIN=cases.cpp bash "$here/build.sh" "$work/tests-$1-patched.src" "$work/cases-$1" -DNDEBUG -rdynamic -ldl
    local bits which
    for bits in 0 128; do
        seq 0 7 | SPIKE_PATCHES=$bits SPIKE_HELP=0 xargs -P 8 -I{} "$work/cases-$1" "$out/cases.txt" "$out/$1-$bits" {} 8
        cat $(seq -f "$out/$1-$bits.%g" 0 7) >"$out/$1-$bits"
        SPIKE_FRESH=1 SPIKE_PATCHES=$bits SPIKE_HELP=0 "$work/cases-$1" "$out/fresh.txt" "$out/$1-fresh-$bits" 0 1
    done
    for which in "" fresh-; do
        local x=$out/$1-${which}0 y=$out/$1-${which}128
        [[ -n $which ]] && mv "$x.0" "$x" && mv "$y.0" "$y"
        if cmp "$x" "$y"; then echo "FLAT ALONE, $1 ${which:-cases}: the same bytes, $(wc -l <"$x") lines"; else
            echo "FLAT ALONE, $1 ${which:-cases}: $(diff "$x" "$y" | grep -c '^<') lines differ"; diff "$x" "$y" | cut -c1-200 | head -20; fi
    done
}
alone pin
alone latest
