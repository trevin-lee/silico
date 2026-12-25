#!/usr/bin/env bash
# Proves the CalculiX build's own guard rejects what it exists to reject. Needs a completed
# `pixi run ccx`. (The import check it shares is proved by third_party/occt/scripts/test-guards.sh.)
# Run through pixi:  pixi run test-ccx-guards
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
check=$root/third_party/calculix/check-shim-absent.sh
lib=$root/target/ccx/install/lib
# shellcheck disable=SC1091
. "$root/target/occt/recipe.env"
# shellcheck disable=SC1091
. "$root/third_party/occt/scripts/test-lib.sh"

expect_pass "check-shim-absent" bash "$check" "$SILICO_LIBM_SHIM" "$lib"/*.a "$lib/CalculiX.o"
# The shim as an object, and slipped into a copy of one of the libraries.
expect_fail_with "check-shim-absent (the shim itself)" "defines what the libm shim does" bash "$check" "$SILICO_LIBM_SHIM" "$lib/CalculiX.o" "$SILICO_LIBM_SHIM"
cp "$lib/libarpack.a" "$tmp/libarpack.a"
chmod u+w "$tmp/libarpack.a"
ar -rs "$tmp/libarpack.a" "$SILICO_LIBM_SHIM"
expect_fail_with "check-shim-absent (inside a library)" "libarpack.a defines what the libm shim does" bash "$check" "$SILICO_LIBM_SHIM" "$lib/libspooles.a" "$tmp/libarpack.a"
# A program linked with the shim is what mustn't be given to anyone.
cat > "$tmp/linked.f90" <<'F'
program linked
  double precision :: x
  x = command_argument_count()
  print *, sin(x)
end program
F
gfortran -o "$tmp/linked" "$tmp/linked.f90" "$SILICO_LIBM_SHIM"
expect_fail_with "check-shim-absent (a linked program)" "linked defines what the libm shim does" bash "$check" "$SILICO_LIBM_SHIM" "$tmp/linked"
echo "not an object" > "$tmp/junk.a"
expect_fail_with "check-shim-absent (unreadable)" "no function in $tmp/junk.a" bash "$check" "$SILICO_LIBM_SHIM" "$tmp/junk.a"
expect_fail_with "check-shim-absent (unreadable shim)" "no function in the shim" bash "$check" "$tmp/junk.a" "$lib/libarpack.a"
expect_fail_with "check-shim-absent (nothing given)" "nothing to check" bash "$check" "$SILICO_LIBM_SHIM"
finish_guards test-ccx-guards
