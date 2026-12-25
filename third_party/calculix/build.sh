#!/usr/bin/env bash
# Builds CalculiX's solver, ccx, with Silico's deterministic recipe (ARCHITECTURE.md,
# Deterministic kernel), as docs/study/simulation-solver.md measured it: pinned sources, each
# checked; pinned patches; the recipe's clang and flags for the C and a pinned gfortran for the
# Fortran; the reference BLAS and LAPACK; no OpenMP; and, if it's switched on below, the libm
# shim in place of the platform's math.
#
# Run through pixi, which puts the pinned gfortran on PATH and builds OCCT first, whose
# recipe.env has the compiler, its flags, and the shim:  pixi run ccx
#
# Everything but the link is shared between checkouts, by the cache OCCT's builds use
# (third_party/occt/scripts/cache.sh), in $SILICO_CCX_CACHE/v1 if that's set, else
# $XDG_CACHE_HOME/silico/ccx/v1, else ~/.cache/silico/ccx/v1. This checkout gets:
#   target/ccx/install  -> the entry's {lib,share}: ccx and its libraries, unlinked, and their
#                          licences
#   target/ccx/src      -> the entry's patched sources
#   target/ccx/ccx      the program, linked here
#
# **The link is kept out of the cache on purpose,** since anyone can read what CI's cache holds,
# and a program linked with the shim mustn't be given to anyone (README.md, Licences). A check
# below fails if anything cached has the shim in it.
set -euo pipefail
export LC_ALL=C
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
here=$root/third_party/calculix
occt_scripts=$root/third_party/occt/scripts
# shellcheck disable=SC1091
. "$occt_scripts/platform.sh"
# SILICO_CXX, SILICO_CXXFLAGS, SILICO_LIBM_SHIM: there only while OCCT's checks pass.
# shellcheck disable=SC1091
. "$root/target/occt/recipe.env"

# The one switch for Silico's libm shim: 1 links it in place of the platform's math, 0 leaves it
# out. It's 0 until it's settled whether ccx needs it (README.md, The platform's math).
libm_shim=0

out=$root/target/ccx
layout=v1
keep_entries=3
cache_root=${SILICO_CCX_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/silico/ccx}
mkdir -p "$out" "$cache_root/$layout/downloads"
cache=$(cd "$cache_root/$layout" && pwd -P)

read_key() { sed -n "s/^$1=//p" "$here/VERSION"; }

cc=$(dirname "$SILICO_CXX")/clang
# C has no C++ library to choose.
cflags="-O2 ${SILICO_CXXFLAGS/ -stdlib=libc++/}"
# -fno-tree-vectorize: gfortran's vectorizer calls glibc's vector sines and powers (libmvec),
#   rounded otherwise than the shim's, picked by the processor, and Linux's alone.
# -std=legacy, -fallow-argument-mismatch: Fortran of three decades.
fflags="-O2 -ffp-contract=off -fno-tree-vectorize -std=legacy -fallow-argument-mismatch -w"
link="-static-libgfortran -static-libquadmath -static-libgcc"
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64)
    SDKROOT=$(xcrun --show-sdk-path)
    export SDKROOT
    sysroot="-isysroot $SDKROOT"
    toolchain_extra() { xcrun --show-sdk-version; }
    ;;
  Linux-x86_64)
    # gfortran links against its own environment's C library, so the C is compiled for it too.
    sysroot="--sysroot=$CONDA_PREFIX/x86_64-conda-linux-gnu/sysroot"
    link="$link -lpthread"
    toolchain_extra() { :; }
    ;;
  *)
    echo "ccx: unsupported platform $(uname -s)-$(uname -m)" >&2
    exit 1
    ;;
esac

# Everything that affects what's cached, with no paths, so checkouts share builds.
stamp=$(
  {
    cat "$here/VERSION" "$here/series" "$0"
    while read -r p; do cat "$here/patches/$p"; done < "$here/series"
    "$cc" --version | head -1
    ls "$CONDA_PREFIX/conda-meta" | grep '\.json$'
    toolchain_extra
    echo "$(uname -sm) $cflags $fflags"
  } | sha256_of | cut -d' ' -f1
)

use_entry() { bash "$occt_scripts/cache.sh" use "$cache" "$stamp" "$out"; }

# fetch NAME: the source VERSION names, downloaded once and checked every time it's used.
fetch() {
  local file=$cache/downloads/$1-$(read_key "$1_sha256").tar.gz part
  if [ ! -f "$file" ]; then
    echo "ccx: downloading $(read_key "$1_url")"
    part=$(mktemp "$cache/downloads/.part-XXXXXX")
    curl -fsSL --retry 5 -o "$part" "$(read_key "$1_url")"
    mv "$part" "$file"
  fi
  if [ "$(sha256_of "$file" | cut -d' ' -f1)" != "$(read_key "$1_sha256")" ]; then
    echo "ccx: checksum mismatch for $file (expected $(read_key "$1_sha256"))" >&2
    exit 1
  fi
  mkdir -p "src/$1"
  tar -xzf "$file" -C "src/$1" "${@:2}"
}

# Compile the files listed on stdin, one object each, side by side; one that fails to compile
# fails the build.
each() { xargs -P "$(getconf _NPROCESSORS_ONLN)" -I{} bash -c "$1" _ {}; }

build() {
  mkdir -p src obj/{calculix,spooles,arpack,lapack} install/{lib,share/licenses}

  # 1. The sources, patched. patch(1), not git apply: inside Silico's repository, git apply
  # skips patches and exits 0.
  fetch calculix --strip-components=1
  fetch spooles
  fetch arpack --strip-components=1
  fetch lapack --strip-components=1
  while read -r p; do
    patch -d "src/${p%%/*}" -p1 --forward --batch --silent < "$here/patches/$p"
  done < "$here/series"
  # Not ours to use: README.md, Licences.
  rm src/calculix/src/cubtri.f
  # What isn't built and isn't needed to say what was.
  rm -rf src/calculix/{doc,pictures,test} src/spooles/{MPI,MT} src/lapack/{CBLAS,DOCS,LAPACKE,TESTING} src/arpack/{EXAMPLES,PARPACK,TESTS}

  # 2. SPOOLES, of 1999, whose C clang 21 takes only without these errors. Its headers are
  # included by their own directories' names.
  export cc cflags fflags sysroot
  find src/spooles -path '*/src/*.c' | sort |
    each '"$cc" $cflags $sysroot -std=gnu89 -w -Wno-error=int-conversion -Wno-error=implicit-function-declaration -Wno-error=incompatible-function-pointer-types -Wno-error=return-type -Wno-error=implicit-int -c "$1" -o obj/spooles/$(echo "$1" | tr / _).o'

  # 3. The reference BLAS, and LAPACK's double precision, with ARPACK's.
  (cd obj/lapack && gfortran $fflags -c ../../src/lapack/SRC/la_constants.f90 ../../src/lapack/SRC/la_xisnan.F90)
  ls src/lapack/BLAS/SRC/*.f src/lapack/BLAS/SRC/*.f90 src/lapack/SRC/[di]*.f src/lapack/SRC/[di]*.f90 \
    src/lapack/INSTALL/{dlamch,droundup_lwork,ilaver}.f | sort |
    each 'gfortran $fflags -Iobj/lapack -c "$1" -o obj/lapack/$(echo "$1" | tr / _).o'
  { ls src/arpack/SRC/*.f src/arpack/UTIL/*.f | grep -vE '/[csz]'; ls src/arpack/UTIL/second*.f*; } | sort -u |
    each 'gfortran $fflags -Isrc/arpack/SRC -Isrc/arpack -c "$1" -o obj/arpack/$(echo "$1" | tr / _).o'

  # 4. CalculiX, with SPOOLES and ARPACK, but for two files its own makefile leaves out too.
  ls src/calculix/src/*.c |
    each '"$cc" $cflags $sysroot -std=gnu11 -w -Wno-error=implicit-function-declaration -Wno-error=int-conversion -Wno-error=incompatible-function-pointer-types -DARCH=Linux -DSPOOLES -DARPACK -DMATRIXSTORAGE -DNETWORKOUT -Isrc/spooles -c "$1" -o obj/calculix/$(basename "$1").o'
  ls src/calculix/src/*.f | grep -vE '/(gauss|xlocal)\.f$' |
    each 'gfortran $fflags -cpp -Isrc/calculix/src -c "$1" -o obj/calculix/$(basename "$1").o'

  # 5. One library of each, and the main program's object by itself.
  mv obj/calculix/CalculiX.c.o install/lib/CalculiX.o
  for name in calculix spooles arpack lapack; do
    find "obj/$name" -name '*.o' | sort | xargs ar -crs "install/lib/lib$name.a"
  done
  cp src/calculix/LICENSE install/share/licenses/calculix.txt
  cp src/arpack/COPYING install/share/licenses/arpack.txt
  cp src/lapack/LICENSE install/share/licenses/lapack.txt
  cp "$here/spooles-licence.txt" install/share/licenses/spooles.txt
  rm -rf obj
  echo "$stamp" > install/.stamp
}

if use_entry; then
  how="up to date"
else
  # Built in a private directory inside the cache, as OCCT is.
  work=$(mktemp -d "$cache/.build-XXXXXX")
  trap 'rm -rf "$work"' EXIT
  echo "ccx: building"
  (
    cd "$work"
    build
  )
  trap - EXIT
  bash "$occt_scripts/cache.sh" publish "$cache" "$stamp" "$work" >/dev/null
  use_entry || { echo "ccx: the build for ${stamp:0:12} isn't in the cache after publishing it" >&2; exit 1; }
  bash "$occt_scripts/cache.sh" prune "$cache" "$keep_entries"
  how=built
fi

lib=$out/install/lib
bash "$here/check-shim-absent.sh" "$SILICO_LIBM_SHIM" "$lib"/*.a "$lib/CalculiX.o"

# The link, in this checkout alone. The new program replaces the old at once, or not at all.
if [ "$libm_shim" = 1 ]; then
  math=$SILICO_LIBM_SHIM
  # Fortran's complex numbers call these of the platform's, and only a model of a rotating or a
  # cyclic part comes to them.
  known="cabs csqrt cexp"
  linked="with the libm shim"
else
  math=-lm
  # All it calls of the platform's math. tests/simulation/math_calls.py says which of them a
  # study's solve comes to.
  known="acos asin atan atan2 cabs cexp cos csqrt exp log log10 logf pow sin sincos __sincos_stret tan tanh"
  linked="with the platform's math"
fi
# shellcheck disable=SC2086
gfortran $link -o "$out/ccx.new" "$lib/CalculiX.o" "$lib/libcalculix.a" "$lib/libspooles.a" "$lib/libarpack.a" "$lib/liblapack.a" "$math"
# fegetround, too, which only reads how the processor rounds: the quad-precision runtime, linked
# in, asks as it reads and writes numbers.
bash "$occt_scripts/check-math-imports.sh" --allow "$known fegetround" "$out/ccx.new"
[ "$libm_shim" = 1 ] || bash "$here/check-shim-absent.sh" "$SILICO_LIBM_SHIM" "$out/ccx.new"
mv "$out/ccx.new" "$out/ccx"
echo "ccx: $how (CalculiX $(read_key calculix_version), $linked, shared build ${stamp:0:12}): $out/ccx"
