#!/usr/bin/env bash
# Temporary (docs/study/simulation-mesher.md's spike): meshkit, and Gmsh and Netgen built
# against Silico's OCCT by its deterministic recipe (target/occt/recipe.env).
#   pixi run bash spike/mesher/build.sh OUT STOCK_ENV
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/../.." && pwd)
out=$1 stock=$2
mkdir -p "$out"
work=$(mktemp -d "${RUNNER_TEMP:-/tmp}/mesher-build.XXXXXX")
occt=$root/target/occt/install
# shellcheck disable=SC1091
. "$root/target/occt/recipe.env"
rpaths="-Wl,-rpath,$occt/lib -Wl,-rpath,$CONDA_PREFIX/lib"
[ "$(uname -s)" = Darwin ] && so=dylib || so=so
sha() { { sha256sum "$1" 2>/dev/null || shasum -a 256 "$1"; } | cut -d' ' -f1; }
jobs=$(getconf _NPROCESSORS_ONLN)

fetch() { # name url sha256
  curl -fsSL --retry 5 --retry-delay 10 -o "$work/$1.tgz" "$2"
  [ "$(sha "$work/$1.tgz")" = "$3" ] || { echo "$1: SHA-256 $(sha "$work/$1.tgz"), not $3" >&2; exit 1; }
  mkdir "$work/$1"
  tar -xzf "$work/$1.tgz" -C "$work/$1" --strip-components=1
  patch -d "$work/$1" -p1 --forward --batch < "$here/$1.patch"
}
checked() { bash "$root/third_party/occt/scripts/check-math-imports.sh" "$@" || echo "RECIPE HOLE: $*"; }

tk=(TKernel TKMath TKG2d TKG3d TKGeomBase TKGeomAlgo TKBRep TKTopAlgo TKPrim TKBO TKBool TKFillet TKOffset TKMesh TKShHealing TKXSBase TKDESTEP TKDE)
# shellcheck disable=SC2086
clang++ -std=c++17 -O2 $SILICO_CXXFLAGS $SILICO_LDFLAGS -I"$occt/include/opencascade" "$here/meshkit.cpp" \
  -o "$out/meshkit" -L"$occt/lib" "${tk[@]/#/-l}" "$SILICO_LIBM_SHIM" $rpaths
checked "$out/meshkit"
[ -z "${ONLY_MESHKIT:-}" ] || exit 0
# shellcheck disable=SC2086
clang++ -std=c++17 -O2 -fPIC -shared $SILICO_CXXFLAGS $SILICO_LDFLAGS -I"$occt/include/opencascade" "$here/readbin.cpp" \
  -o "$out/libreadbin.$so" -L"$occt/lib" -lTKernel -lTKMath -lTKBRep -lTKG3d -lTKG2d -lTKGeomBase $rpaths

build_gmsh() (
  set -euo pipefail
  fetch gmsh https://gmsh.info/src/gmsh-4.15.2-source.tgz be3f66f225d27ba9fa014f07e83169285da8a051b0e8ab7103d88066b39bdd3e
  clang -O2 -fPIC -fvisibility=hidden -c "$here/silico_rand.c" -o "$work/silico_rand.o"
  flags="$SILICO_CXXFLAGS -DEIGEN_DONT_VECTORIZE -Drand=silico_rand -Dsrand=silico_srand"
  CASROOT=$occt cmake -S "$work/gmsh" -B "$work/gmsh-build" -G Ninja \
    -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_C_FLAGS="$flags" -DCMAKE_CXX_FLAGS="$flags" \
    -DCMAKE_C_FLAGS_RELEASE="-O2 -DNDEBUG" -DCMAKE_CXX_FLAGS_RELEASE="-O2 -DNDEBUG" \
    -DCMAKE_SHARED_LINKER_FLAGS="$SILICO_LDFLAGS $SILICO_SHIM_HIDE_FLAG $rpaths" \
    -DCMAKE_EXE_LINKER_FLAGS="$SILICO_LDFLAGS $rpaths" \
    -DCMAKE_CXX_STANDARD_LIBRARIES="$SILICO_LIBM_SHIM $work/silico_rand.o" \
    -DENABLE_BUILD_SHARED=ON -DGMSH_RELEASE=1 -DGMSH_PACKAGER=silico -DGMSH_HOST=silico \
    -DENABLE_FLTK=OFF -DENABLE_OPENMP=OFF -DENABLE_BLOSSOM=OFF -DENABLE_CAIRO=OFF -DENABLE_MED=OFF \
    -DENABLE_CGNS=OFF -DENABLE_GMP=OFF -DENABLE_OCC_CAF=OFF -DENABLE_PETSC=OFF -DENABLE_SLEPC=OFF \
    -DENABLE_MUMPS=OFF -DENABLE_MMG=OFF -DENABLE_GETDP=OFF -DENABLE_POPPLER=OFF -DENABLE_P4EST=OFF \
    -DENABLE_GEOMETRYCENTRAL=OFF -DENABLE_MPEG_ENCODE=OFF -DENABLE_TESTS=OFF -DENABLE_TOUCHBAR=OFF \
    -DENABLE_OS_SPECIFIC_INSTALL=OFF > "$out/gmsh-cmake.log" 2>&1 || { tail -40 "$out/gmsh-cmake.log" >&2; exit 1; }
  grep -iE "build options|found|occ" "$out/gmsh-cmake.log" | tail -20
  time cmake --build "$work/gmsh-build" --target shared -j "$jobs" > "$out/gmsh-build.log" 2>&1 \
    || { grep -E "error|FAILED|undefined" "$out/gmsh-build.log" | head -40 >&2; exit 1; }
  mkdir -p "$out/gmsh"
  cp "$work/gmsh-build"/libgmsh.* "$out/gmsh/"
  checked "$(find "$out/gmsh" -type f -name 'libgmsh*' | head -1)"
  cp "$work/gmsh/api/gmsh.py" "$out/gmsh/"
)
build_netgen() (
  set -euo pipefail
  fetch netgen https://github.com/NGSolve/netgen/archive/refs/tags/v6.2.2602.tar.gz "$(cat "$here/netgen.sha256")"
  # -L here: nglib is declared before the point its CMakeLists.txt learns of OCCT's directory.
  link="$SILICO_LDFLAGS $SILICO_SHIM_HIDE_FLAG -L$occt/lib $rpaths"
  cmake -S "$work/netgen" -B "$work/netgen-build" -G Ninja \
    -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_C_FLAGS="$SILICO_CXXFLAGS" -DCMAKE_CXX_FLAGS="$SILICO_CXXFLAGS" \
    -DCMAKE_C_FLAGS_RELEASE="-O2 -DNDEBUG" -DCMAKE_CXX_FLAGS_RELEASE="-O2 -DNDEBUG" \
    -DCMAKE_SHARED_LINKER_FLAGS="$link" -DCMAKE_MODULE_LINKER_FLAGS="$link" \
    -DCMAKE_EXE_LINKER_FLAGS="$SILICO_LDFLAGS -L$occt/lib $rpaths" -DCMAKE_CXX_STANDARD_LIBRARIES="$SILICO_LIBM_SHIM" \
    -DCMAKE_INSTALL_PREFIX="$out/netgen" \
    -DNG_INSTALL_DIR_PYTHON=python -DNG_INSTALL_DIR_LIB=lib -DNG_INSTALL_DIR_BIN=bin \
    -DNG_INSTALL_DIR_INCLUDE=include -DNG_INSTALL_DIR_CMAKE=lib/cmake/netgen -DNG_INSTALL_DIR_RES=share/res \
    -DNETGEN_VERSION_GIT=v6.2.2602-0 \
    -DUSE_GUI=OFF -DUSE_PYTHON=ON -DUSE_NATIVE_ARCH=OFF -DUSE_SUPERBUILD=OFF -DBUILD_STUB_FILES=OFF \
    -DPREFER_SYSTEM_PYBIND11=ON -DBUILD_FOR_CONDA=ON -DUSE_MPI=OFF -DUSE_CGNS=OFF -DUSE_JPEG=OFF -DUSE_MPEG=OFF \
    -DOpenCASCADE_INCLUDE_DIR="$occt/include/opencascade" -DOpenCASCADE_LIBRARY_DIR="$occt/lib" \
    -DPython3_ROOT_DIR="$stock" -DPython3_EXECUTABLE="$stock/bin/python" -DPython3_FIND_STRATEGY=LOCATION \
    -Dpybind11_DIR="$stock/share/cmake/pybind11" -DZLIB_ROOT="$stock" \
    > "$out/netgen-cmake.log" 2>&1 || { tail -40 "$out/netgen-cmake.log" >&2; exit 1; }
  time cmake --build "$work/netgen-build" -j "$jobs" > "$out/netgen-build.log" 2>&1 \
    || { grep -E "error|FAILED|undefined" "$out/netgen-build.log" | head -40 >&2; exit 1; }
  cmake --install "$work/netgen-build" > "$out/netgen-install.log" 2>&1 || { tail -20 "$out/netgen-install.log" >&2; exit 1; }
  while IFS= read -r lib; do checked "$lib"; done < <(find "$out/netgen" -type f \( -name '*.so' -o -name '*.dylib' \))
)
# Each on its own (`&`, so bash keeps errexit inside), so one's failure doesn't hide the other's.
failed=
if [ ! -f "$out/gmsh/gmsh.py" ]; then build_gmsh & wait $! || failed="$failed gmsh"; fi
if [ ! -d "$out/netgen/python/netgen" ]; then build_netgen & wait $! || failed="$failed netgen"; fi
[ -z "$failed" ] || { echo "not built:$failed" >&2; exit 1; }
du -sh "$out"/*
