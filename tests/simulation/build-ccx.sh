#!/usr/bin/env bash
# CalculiX, SPOOLES, ARPACK, and the reference BLAS and LAPACK from source under the flags of
# Silico's recipe (third_party/occt/build.sh), into one binary, WORK/ccx-recipe, as
# docs/study/simulation-solver.md measured it. Evidence for that note and a start on a real
# build, which would carry conda-forge's patches. It fails if a source or a compiler isn't the one
# measured, or if the binary calls platform math the study doesn't know of.
# The shim it links is Silico's, AGPL-3.0-or-later: the study's section 1 says what that means for
# giving the binary to anyone.
# Usage: build-ccx.sh TOOLS WORK, TOOLS a pixi environment with clang 21.1.8 and gfortran 15.3.0.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
tools=$1 work=$2
mkdir -p "$work" && cd "$work"
export PATH=$tools/bin:$PATH
jobs=$(getconf _NPROCESSORS_ONLN)

list=$root/third_party/occt/scripts/inexact-math.txt
no_builtins=$(awk '!/^#/ && NF {printf "-fno-builtin-%s -fno-builtin-%sf -fno-builtin-%sl ", $1, $1, $1}' "$list")
cflags="-O2 -ffp-contract=off -fmath-errno $no_builtins"
# Unvectorized, since gfortran's vectorizer calls glibc's vector sines and powers (libmvec), which
# are rounded otherwise than the shim's, picked by the processor, and Linux's alone.
fflags="-O2 -ffp-contract=off -fno-tree-vectorize -std=legacy -fallow-argument-mismatch -w"
if [ "$(uname)" = Darwin ]; then
  triple=aarch64-apple-darwin
  sysroot="-isysroot $(xcrun --show-sdk-path)"
  export SDKROOT=$(xcrun --show-sdk-path)
else
  triple=x86_64-unknown-linux-gnu
  sysroot="--sysroot=$tools/x86_64-conda-linux-gnu/sysroot"
fi
clang --version | grep -F 'version 21.1.8'
gfortran --version | grep -F ' 15.3.0'

fetch() { curl -fsSL --retry 5 -o "$1" "$2" && echo "$3  $1" | shasum -a 256 -c -; }
fetch spooles.tgz http://www.netlib.org/linalg/spooles/spooles.2.2.tgz a84559a0e987a1e423055ef4fdf3035d55b65bbe4bf915efaa1a35bef7f8c5dd
fetch lapack.tgz https://github.com/Reference-LAPACK/lapack/archive/refs/tags/v3.12.1.tar.gz 2ca6407a001a474d4d4d35f3a61550156050c48016d949f0da0529c0aa052422
fetch arpack.tgz https://github.com/opencollab/arpack-ng/archive/refs/tags/3.9.1.tar.gz f6641deb07fa69165b7815de9008af3ea47eb39b2bb97521fbf74c97aba6e844
mkdir -p spooles lapack arpack obj/{spooles,lapack,arpack,ccx}
tar -xzf spooles.tgz -C spooles
tar -xzf lapack.tgz -C lapack --strip-components=1
tar -xzf arpack.tgz -C arpack --strip-components=1
git clone -q --depth 1 --branch v2.24 https://github.com/Dhondtguido/CalculiX ccx
[ "$(git -C ccx rev-parse HEAD)" = 57a4e718102da4af484911f9c3cd753849d454ab ]

SECONDS=0
took() { echo "== $1: ${SECONDS} s on $jobs CPUs"; SECONDS=0; }

# The shim, as third_party/occt/build.sh builds it.
(cd "$root" && CARGO_TARGET_DIR=$work/shim cargo rustc --quiet --manifest-path third_party/occt/libm-shim/Cargo.toml \
  --release --target "$triple" --crate-type staticlib -- --emit=obj)
shim=$(find "$work/shim/$triple/release" -type f -name 'silico_libm_shim-*.o')
took "the libm shim"

# Each file's object, side by side; a file that doesn't compile fails the build.
each() { xargs -P "$jobs" -I{} bash -c "$1" _ {}; }

find spooles -path '*/src/*.c' ! -path '*/MPI/*' ! -path '*/MT/*' >spooles.list
export cflags fflags sysroot
each 'clang $cflags $sysroot -std=gnu89 -w -Wno-error=int-conversion -Wno-error=implicit-function-declaration -Wno-error=incompatible-function-pointer-types -Wno-error=return-type -Wno-error=implicit-int -c "$1" -o obj/spooles/$(echo "$1" | tr / _).o' <spooles.list
took "SPOOLES ($(wc -l <spooles.list) files)"

(cd obj/lapack && gfortran $fflags -c ../../lapack/SRC/la_constants.f90 ../../lapack/SRC/la_xisnan.F90)
ls lapack/BLAS/SRC/*.f lapack/BLAS/SRC/*.f90 lapack/SRC/[di]*.f lapack/SRC/[di]*.f90 \
  lapack/INSTALL/{dlamch,droundup_lwork,ilaver}.f | grep -vE '/(la_constants|la_xisnan)' | sort -u >lapack.list
each 'gfortran $fflags -Iobj/lapack -c "$1" -o obj/lapack/$(echo "$1" | tr / _).o' <lapack.list
took "BLAS and LAPACK ($(wc -l <lapack.list) files)"

ls arpack/SRC/*.f arpack/UTIL/*.f | grep -vE '/[csz]' >arpack.list
ls arpack/UTIL/second*.f* >>arpack.list || true
sort -u arpack.list -o arpack.list
each 'gfortran $fflags -Iarpack/SRC -Iarpack -c "$1" -o obj/arpack/$(echo "$1" | tr / _).o' <arpack.list
took "ARPACK ($(wc -l <arpack.list) files)"

ls ccx/src/*.c ccx/src/*.f | grep -vE '/(gauss|xlocal)\.f$' >ccx.list
export defines='-DARCH=Linux -DSPOOLES -DARPACK -DMATRIXSTORAGE -DNETWORKOUT -Ispooles'
grep '\.c$' ccx.list | each 'clang $cflags $sysroot -std=gnu11 -w -Wno-error=implicit-function-declaration -Wno-error=int-conversion -Wno-error=incompatible-function-pointer-types $defines -c "$1" -o obj/ccx/$(basename "$1").o'
grep '\.f$' ccx.list | each 'gfortran $fflags -cpp -Iccx/src -c "$1" -o obj/ccx/$(basename "$1").o'
took "CalculiX ($(wc -l <ccx.list) files)"

# Built without OpenMP, whose one call its Fortran makes this answers.
echo 'int omp_get_thread_num_(void) { return 0; }' >omp.c
clang $cflags $sysroot -c omp.c -o obj/ccx/omp.c.o
for lib in spooles lapack arpack ccx; do
  rm -f lib$lib.a
  find obj/$lib -name '*.o' ! -name 'CalculiX.c.o' | sort | xargs ar -crs lib$lib.a
done
if [ "$(uname)" = Darwin ]; then
  gfortran -static-libgfortran -static-libgcc -o ccx-recipe obj/ccx/CalculiX.c.o libccx.a libspooles.a libarpack.a liblapack.a "$shim"
  xcrun strip -x ccx-recipe
  otool -L ccx-recipe
else
  gfortran -static-libgfortran -static-libgcc -o ccx-recipe obj/ccx/CalculiX.c.o libccx.a libspooles.a libarpack.a liblapack.a "$shim" -lpthread -lm
  strip ccx-recipe
  ldd ccx-recipe
fi
took "the link"
ls -l ccx-recipe
"$work/ccx-recipe" -v || true

# What it calls of the platform's math: the three complex functions the study names, and no more.
# The check knows libm alone, so libmvec, a library of its own, is looked for besides.
found=$(bash "$root/third_party/occt/scripts/check-math-imports.sh" "$work/ccx-recipe" 2>&1 || true)
echo "$found"
case "$found" in *'imports of inexact platform math'* | OK:*) ;; *) echo "the import check didn't run" >&2; exit 1 ;; esac
if echo "$found" | grep -E '^  ' | grep -vE ': (cabs|csqrt|cexp)$'; then
  echo "calls platform math the study doesn't know of" >&2
  exit 1
fi
if [ "$(uname)" = Linux ] && readelf -d ccx-recipe | grep libmvec; then
  echo "calls glibc's vector math" >&2
  exit 1
fi
