#!/usr/bin/env bash
# Checks what tests/proptest-failures.py reports of a round the exploration's end cut off
# (tests/proptest-explore.sh): a test still running then is no failure, while a crash, a
# test past its own limit, and a property that failed in the same round still are, and one
# SIGTERM ends in a round that wasn't cut off is too.
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/silico-proptest-failures.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

fail() {
  echo "proptest-failures: $*" >&2
  exit 1
}

# As nextest 0.9.146 writes them, in a run `timeout` stopped with SIGTERM while
# still_running ran, but for the property's output, which is proptest's.
cat >"$tmp/round.xml" <<'XML'
<?xml version="1.0" encoding="UTF-8"?>
<testsuites name="nextest-run" tests="5" skipped="0" failures="4" errors="0">
    <testsuite name="s" tests="5" skipped="0" errors="0" failures="4">
        <testcase name="passes" classname="s" time="0.005"/>
        <testcase name="aborts" classname="s" time="0.071">
            <failure message="process aborted with signal 6 (SIGABRT)" type="test abort">process aborted with signal 6 (SIGABRT)</failure>
        </testcase>
        <testcase name="past_its_limit" classname="s" time="2.002">
            <failure type="test timeout"/>
        </testcase>
        <testcase name="a_property" classname="s" time="1.5">
            <failure message="thread 'a_property' panicked at src/lib.rs:2:22" type="test failure with exit code 101"/>
            <system-err>Test failed: no.
minimal failing input: x = 1
	successes: 3
</system-err>
        </testcase>
        <testcase name="still_running" classname="s" time="14.924">
            <failure message="process aborted with signal 15 (SIGTERM)" type="test abort">process aborted with signal 15 (SIGTERM)</failure>
        </testcase>
    </testsuite>
</testsuites>
XML
: >"$tmp/reruns.tsv"

# The names `list` gives, and those `render` puts in failures.md.
listed() {
  python3 -I "$repo/tests/proptest-failures.py" list "$tmp/round.xml" "$@" | cut -f 3 | sort | paste -sd ' ' -
}
rendered() {
  rm -rf "$tmp/out"
  mkdir "$tmp/out"
  python3 -I "$repo/tests/proptest-failures.py" render "$tmp/round.xml" 7 abc "$tmp/out" "$tmp/reruns.tsv" "$@"
  cut -d '`' -f 4 "$tmp/out/failures.md" | sort | paste -sd ' ' -
}

for what in listed rendered; do
  got=$($what cut-off)
  [ "$got" = "a_property aborts past_its_limit" ] || fail "a round cut off, $what: $got"
  got=$($what)
  [ "$got" = "a_property aborts past_its_limit still_running" ] || fail "a round not cut off, $what: $got"
done
echo "proptest-failures: 4 checks passed"
