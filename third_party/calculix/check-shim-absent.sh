#!/usr/bin/env bash
# Fails if any of the given files has Silico's libm shim in it: if one of them defines a function
# the shim defines. What's cached, and so can be read by anyone, must never hold the shim beside
# CalculiX, and nor must a program that's given to anyone (README.md, Licences).
# Usage: check-shim-absent.sh <the shim's object> <object, static library, or program>...
set -euo pipefail
export LC_ALL=C
defined() { nm "$1" 2>/dev/null | awk 'NF == 3 && $2 ~ /^[A-TV-Z]$/ { print $3 }' | sort -u; }
shim=$(defined "$1" || true)
[ -n "$shim" ] || { echo "FAIL: nm finds no function in the shim, $1" >&2; exit 1; }
shift
[ $# -gt 0 ] || { echo "FAIL: nothing to check" >&2; exit 1; }
for f in "$@"; do
  has=$(defined "$f" || true)
  [ -n "$has" ] || { echo "FAIL: nm finds no function in $f" >&2; exit 1; }
  both=$(comm -12 <(echo "$shim") <(echo "$has"))
  if [ -n "$both" ]; then
    echo "FAIL: $f defines what the libm shim does:" $both >&2
    exit 1
  fi
done
echo "OK: the libm shim is in none of them ($# files checked)"
