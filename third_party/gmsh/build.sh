#!/usr/bin/env bash
# Builds Gmsh, the simulation workspace's mesher, with Silico's deterministic recipe
# (ARCHITECTURE.md, Deterministic kernel) against Silico's own OCCT, as
# docs/study/simulation-mesher.md measured it: a pinned, checked source; the patches in `series`;
# the recipe's clang and flags; one sequence of random numbers on every platform (rand.c); and
# nothing of Gmsh's but what a solid's mesh is made by. A static library, which crates/silico-kernel
# links into silico-mesh-worker alone, with the libm shim every worker carries.
#
# Run through pixi, which builds OCCT first, whose recipe.env has the compiler and its flags:
#   pixi run gmsh
#
# Builds are shared between checkouts, by the cache OCCT's use (third_party/occt/scripts/cache.sh),
# in $SILICO_GMSH_CACHE/v1 if that's set, else $XDG_CACHE_HOME/silico/gmsh/v1, else
# ~/.cache/silico/gmsh/v1. This checkout gets:
#   target/gmsh/install  -> the entry's {include,lib,share}
#   target/gmsh/src      -> the source it was compiled from, patched, and nothing else of contrib/
set -euo pipefail
export LC_ALL=C
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
here=$root/third_party/gmsh
occt_scripts=$root/third_party/occt/scripts
# shellcheck disable=SC1091
. "$occt_scripts/platform.sh"
# SILICO_CXX, SILICO_CXXFLAGS, and SILICO_LDFLAGS: there only while OCCT's checks pass.
# shellcheck disable=SC1091
. "$root/target/occt/recipe.env"

out=$root/target/gmsh
layout=v1
keep_entries=3
cache_root=${SILICO_GMSH_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/silico/gmsh}
mkdir -p "$out" "$cache_root/$layout/downloads"
cache=$(cd "$cache_root/$layout" && pwd -P)

read_key() { sed -n "s/^$1=//p" "$here/VERSION"; }

# EIGEN_DONT_VECTORIZE: Eigen's vectors are each processor's own width, and its sums' order theirs.
# EIGEN_MPL2_ONLY: a file of Eigen's under the LGPL is a compile error.
flags="$SILICO_CXXFLAGS -DEIGEN_DONT_VECTORIZE -DEIGEN_MPL2_ONLY -Drand=silico_rand -Dsrand=silico_srand"

# All of Gmsh that's built; `contents` says what each is for. The rest is off, and its directories
# under contrib/ aren't there when it's built: windows, file formats, plugins, solvers, other
# meshers, threads, and two directories that aren't free software (README.md, Licences).
options=(
  -DDEFAULT=OFF -DENABLE_MESH=ON -DENABLE_OCC=ON -DENABLE_NETGEN=ON -DENABLE_ALGLIB=ON -DENABLE_EIGEN=ON
  -DENABLE_GMP=OFF -DENABLE_TINYOBJLOADER=OFF -DENABLE_BUILD_LIB=ON
  -DGMSH_RELEASE=1 -DGMSH_HOST=silico -DGMSH_PACKAGER=silico
)

# Everything that affects what's cached, with no paths, so checkouts share builds. OCCT's own stamp
# stands for the compiler, the platform, and the headers Gmsh is built on.
stamp=$(
  {
    cat "$here/VERSION" "$here/series" "$here/rand.c" "$here/contents" "$here/scripts/check-contents.sh" "$here/build.sh"
    cat "$root/target/occt/install/.stamp"
    while read -r p; do cat "$here/patches/$p"; done < "$here/series"
    echo "$flags"
  } | sha256_of | cut -d' ' -f1
)

use_entry() { bash "$occt_scripts/cache.sh" use "$cache" "$stamp" "$out"; }

if use_entry; then
  echo "gmsh: up to date (Gmsh $(read_key version), shared build ${stamp:0:12})"
  exit 0
fi

# Built in a private directory inside the cache, as OCCT is, so a build that fails or is stopped
# leaves no half-written entry.
work=$(mktemp -d "$cache/.build-XXXXXX")
trap 'rm -rf "$work"' EXIT

# 1. The pinned source, checked each time it's used, and patched. patch(1), not git apply: inside
# Silico's repository, git apply skips patches and exits 0.
tarball=$cache/downloads/gmsh-$(read_key sha256).tgz
if [ ! -f "$tarball" ]; then
  echo "gmsh: downloading $(read_key url)"
  part=$(mktemp "$cache/downloads/.part-XXXXXX")
  curl -fsSL --retry 5 -o "$part" "$(read_key url)"
  mv "$part" "$tarball"
fi
if [ "$(sha256_of "$tarball" | cut -d' ' -f1)" != "$(read_key sha256)" ]; then
  # Not kept, so that the next build downloads it again.
  rm -f "$tarball"
  echo "gmsh: what came from $(read_key url) isn't what it was: its hash isn't $(read_key sha256)" >&2
  exit 1
fi
mkdir -p "$work/src"
tar -xzf "$tarball" -C "$work/src" --strip-components=1
while read -r p; do
  patch -d "$work/src" -p1 --forward --batch --silent < "$here/patches/$p"
done < "$here/series"
# Only what `contents` lists of contrib/ is there to be built, and kept with the library as its
# source: two of the others aren't free software.
for dir in "$work/src/contrib"/*/; do
  grep -q "^contrib/$(basename "$dir")/ | " "$here/contents" || rm -rf "$dir"
done

# 2. The library. __FILE__ in a message would carry this build's path, and Gmsh compiles in the
# day it was built, which CMake takes from SOURCE_DATE_EPOCH.
prefix_map="-ffile-prefix-map=$work=gmsh"
export SOURCE_DATE_EPOCH=0
echo "gmsh: building"
CASROOT=$root/target/occt/install cmake -S "$work/src" -B "$work/build" -G Ninja \
  -DCMAKE_C_COMPILER="$(dirname "$SILICO_CXX")/clang" -DCMAKE_CXX_COMPILER="$SILICO_CXX" \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
  -DCMAKE_C_FLAGS="$flags $prefix_map" -DCMAKE_CXX_FLAGS="$flags $prefix_map" \
  -DCMAKE_C_FLAGS_RELEASE="-O2 -DNDEBUG" -DCMAKE_CXX_FLAGS_RELEASE="-O2 -DNDEBUG" \
  -DCMAKE_EXE_LINKER_FLAGS="$SILICO_LDFLAGS" \
  "${options[@]}" > "$out/cmake.log" 2>&1 || { tail -40 "$out/cmake.log" >&2; exit 1; }
# What CMake doesn't find it leaves out, and goes on.
for has in Mesh Netgen OpenCASCADE TetGen/BR 'ALGLIB\[contrib\]' 'Eigen\[contrib\]'; do
  grep -qE "Build options:.* $has( |$)" "$out/cmake.log" || { echo "gmsh: built without $has" >&2; grep "Build options" "$out/cmake.log" >&2; exit 1; }
done
cmake --build "$work/build" --target lib -- -k 0 > "$out/build.log" 2>&1 || { grep -E "error|FAILED" "$out/build.log" | head -30 >&2; exit 1; }

# The archive is made again from its objects, each member named by its source's whole path (its `/`
# as `@`), so the library itself says what's in it: `ar t libgmsh.a`.
objects=$work/build/CMakeFiles/lib.dir
named=$work/build/members
mkdir -p "$named" "$work/install/"{include,lib,share/licenses}
(cd "$objects" && find . -name '*.o' | sed 's|^\./||') | sort | while read -r object; do
  mv "$objects/$object" "$named/$(echo "$object" | tr / @)"
done
"$(dirname "$SILICO_CXX")/clang" -O2 -fPIC -c "$here/rand.c" -o "$named/silico@rand.c.o"
ar=$(sed -n 's/^CMAKE_AR:FILEPATH=//p' "$work/build/CMakeCache.txt")
(cd "$named" && LC_ALL=C "$ar" -rcs "$work/install/lib/libgmsh.a" ./*.o)

# 3. What's in it, and every file of Gmsh's that was read to make it, is on the list.
{
  "$ar" t "$work/install/lib/libgmsh.a" | grep '\.o$' | sed 's/\.o$//' | tr @ /
  ninja -C "$work/build" -t deps | sed -n "s|^ *\($work/src/\)|\1|p" | sed "s|^$work/src/||"
} | sort -u > "$out/contents"
bash "$here/scripts/check-contents.sh" "$here/contents" "$work/src" < "$out/contents"

cp "$work/src/api/gmsh.h" "$work/install/include/"
cp "$work/src/LICENSE.txt" "$work/src/CREDITS.txt" "$here/contents" "$work/install/share/licenses/"
cp "$here/rand.c" "$work/src/"
rm -rf "$work/build"
echo "$stamp" > "$work/install/.stamp"

# 4. Published. If another checkout published the same stamp first, its build is used.
trap - EXIT
bash "$occt_scripts/cache.sh" publish "$cache" "$stamp" "$work" >/dev/null
use_entry || { echo "gmsh: the build for ${stamp:0:12} isn't in the cache after publishing it" >&2; exit 1; }
bash "$occt_scripts/cache.sh" prune "$cache" "$keep_entries"
echo "gmsh: built $(read_key version) (shared build ${stamp:0:12})"
