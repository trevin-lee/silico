#!/usr/bin/env bash
# The answers by hand worked again, and cases.json with them (by_hand.py). Then CalculiX as
# `pixi run ccx` built it, held to what docs/study/simulation-solver.md found: every
# answer by hand within its mesh's allowance (check.py), every value to the digits CalculiX gives
# (values.txt), the results of 54 generated studies, twice, to the bit (studies.txt), thin parts
# taken or refused by their balance as they should be (thin.py), and the platform's math the
# studies' solves call and take constants from (math_calls.py). The two files are one build's on
# both platforms, so passing on each is agreeing with the other.
# What was found is left in OUT. The two files are a reference, as those of tests/determinism are:
# they're changed only once it's known why, with the maintainer's approval.
# Run through pixi:  pixi run test-ccx
# Usage: run.sh CCX [OUT]
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ccx=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
out=${2:-$(mktemp -d)}
mkdir -p "$out"
failed=0
python3 -B "$here/by_hand.py" || failed=1
python3 -B "$here/check.py" "$ccx" 1 "$out/values.txt" || failed=1
python3 -B "$here/measure.py" studies "$ccx" > "$out/studies.txt" || failed=1
python3 -B "$here/measure.py" studies "$ccx" | cmp - "$out/studies.txt" || { echo "two runs of the studies differ" >&2; failed=1; }
python3 -B "$here/thin.py" "$ccx" || failed=1
python3 -B "$here/math_calls.py" "$ccx" || failed=1
for file in values.txt studies.txt; do
  diff "$here/$file" "$out/$file" || { echo "$file isn't what was found before (above); what was found now is in $out" >&2; failed=1; }
done
exit $failed
