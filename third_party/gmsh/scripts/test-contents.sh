#!/usr/bin/env bash
# Proves check-contents.sh: that nothing gets into Gmsh's library but what third_party/gmsh/contents
# lists, or what is Gmsh's own by its notice.
#
#   pixi run test-gmsh-contents
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck disable=SC1091
. "$here/../../occt/scripts/test-lib.sh"

src=$tmp/src
mkdir -p "$src/src/mesh" "$src/contrib/Kept/deep" "$src/contrib/Other"
notice='// Gmsh - Copyright (C) 1997-2025 C. Geuzaine, J.-F. Remacle
//
// See the LICENSE.txt file in the Gmsh root directory for license information.'
{ echo "$notice"; echo 'int own() { return 1; }'; } > "$src/src/mesh/own.cpp"
{ echo "$notice"; echo 'Msg::Direct("Copyright (C) 1997-2025 C. Geuzaine and J.-F. Remacle");'; } > "$src/src/mesh/says.cpp"
{ echo "$notice"; echo '  // Adapted from Else - Copyright (C) 2019, Someone Else'; } > "$src/src/mesh/adapted.cpp"
{ echo "$notice"; echo '// Placed in the public domain by Someone'; } > "$src/src/mesh/domain.cpp"
# Gmsh's first line over another licence, as src/common/GmshSocket.h has.
printf '%s\n' '// Gmsh - Copyright (C) 1997-2025 C. Geuzaine, J.-F. Remacle' '//' '// Permission is hereby granted' > "$src/src/mesh/other-terms.h"
echo 'int bare;' > "$src/src/mesh/bare.cpp"
# Its own notice doesn't let a contributed directory in.
echo "$notice" > "$src/contrib/Other/glue.cpp"

list=$tmp/contents
printf '%s\n' '# a comment' '' 'contrib/Kept/ | MIT | kept' 'src/mesh/bare.cpp | public domain | bare' > "$list"
check() { # <contents> <file>...
  local contents=$1
  shift
  printf '%s\n' "$@" | bash "$here/check-contents.sh" "$contents" "$src"
}
sound=(contrib/Kept/a.cpp contrib/Kept/deep/b.h src/mesh/bare.cpp src/mesh/own.cpp src/mesh/says.cpp)

expect_pass "the contents check" check "$list" "${sound[@]}"
for file in contrib/Other/glue.cpp contrib/Kept.cpp contrib/KeptToo/a.cpp src/mesh/adapted.cpp \
  src/mesh/domain.cpp src/mesh/other-terms.h src/mesh/missing.cpp src/mesh/bare.cpp.o; do
  expect_fail_with "the contents check ($file)" "$file is compiled in, and isn't in" \
    check "$list" "${sound[@]}" "$file"
done
expect_fail_with "the contents check (a line nothing matches)" "src/mesh/bare.cpp is in" \
  check "$list" contrib/Kept/a.cpp src/mesh/own.cpp
expect_fail_with "the contents check (no files)" "no file was given" \
  bash "$here/check-contents.sh" /dev/null "$src" < /dev/null
expect_fail_with "the contents check (a line without a licence)" "isn't \"path | licence" \
  check <(echo 'contrib/Kept/ | MIT') contrib/Kept/a.cpp

finish_guards "gmsh contents"
