#!/usr/bin/env bash
# Checks what tests/proptest-failures.py reports of a round the exploration's end cut off
# (tests/proptest-explore.sh): a test still running then is no failure, while a crash, a
# test past its own limit, a property that failed in the same round, one that had panicked
# and was cut while it shrank, and a test SIGTERM ended and nextest tried again still are,
# and one SIGTERM ends in a round that wasn't cut off is too. A test that failed a try, its
# retries cut off with the round, which only the round's log names, is one unless it passes
# run again alone.
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/silico-proptest-failures.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

fail() {
  echo "proptest-failures: $*" >&2
  exit 1
}

# As nextest 0.9.146 writes them, in a run `timeout` stopped with SIGTERM while
# still_running ran, but for the property's output, which is proptest's, and the last three,
# which are written from its source.
cat >"$tmp/round.xml" <<'XML'
<?xml version="1.0" encoding="UTF-8"?>
<testsuites name="nextest-run" tests="8" skipped="0" failures="7" errors="0">
    <testsuite name="s" tests="8" skipped="0" errors="0" failures="7">
        <testcase name="passes" classname="s" time="0.005">
            <flakyFailure message="process aborted with signal 6 (SIGABRT)" type="test abort"/>
        </testcase>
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
        <testcase name="still_running_and_leaked" classname="s" time="14.924">
            <failure message="process aborted with signal 15 (SIGTERM)" type="test abort (leaked handles)"/>
        </testcase>
        <testcase name="cut_while_it_shrank" classname="s" time="14.924">
            <failure message="2 errors occurred executing test" type="test abort">process aborted with signal 15 (SIGTERM)</failure>
        </testcase>
        <testcase name="tried_again" classname="s" time="0.071">
            <failure message="process aborted with signal 15 (SIGTERM)" type="test abort"/>
            <rerunFailure message="process aborted with signal 15 (SIGTERM)" type="test abort"/>
        </testcase>
    </testsuite>
</testsuites>
XML
# The same round's log, its lines as nextest 0.9.146 writes them. The report has no result of a
# test whose retries were cut off. Each of the retried ones failed a try, by one of nextest's
# words for it, or had panicked and was cut while it shrank; cut_first_try was only running.
cat >"$tmp/round.log" <<'LOG'
    Starting 14 tests across 2 binaries
  TRY 1 ABRT [   0.071s] (───) s passes
  TRY 2 PASS [   0.005s] (1/14) s passes
  TRY 1 ABRT [   0.071s] (───) s aborts
  TRY 2 ABRT [   0.071s] (───) s aborts
  TRY 3 ABRT [   0.071s] (2/14) s aborts
  TRY 1 FAIL [   1.500s] (───) s::it retried::a_property
  TRY 1 ABRT [   0.071s] (───) s::it retried::another_property
  TRY 1 TRMNTG [>300.000s] (───) s retried_past_its_limit
  TRY 1 TMT [ 300.004s] (───) s retried_past_its_limit
  TRY 1 SIG 34 [   0.071s] (───) s retried_signalled
        SLOW [> 60.000s] (───) s cut_first_try
  Cancelling due to signal: 5 tests still running
  TRY 1 TERM [  70.924s] (───) s cut_first_try
  stderr ───

    thread 'its_worker' (12) panicked at src/lib.rs:9:9:
    (test aborted with signal 15: SIGTERM)
  TRY 1 TERM [  30.924s] (───) s retried_while_it_shrank
  stderr ───

    thread 'retried_while_it_shrank' (13) panicked at src/lib.rs:8:9:
    (test aborted with signal 15: SIGTERM)
  TRY 2 TERM [  14.924s] (───) s retried_ended_twice
    (test aborted with signal 15: SIGTERM)
  TRY 2 TERM [  14.924s] (───) s::it retried::a_property
     SIGTERM [  14.924s] (6/14) s still_running
     Summary [ 371.930s] 9/14 tests run: 1 passed, 8 failed, 0 skipped
  TRY 3 ABRT [   0.071s] (2/14) s aborts
LOG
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

failed="a_property aborts cut_while_it_shrank past_its_limit"
retried="retried::a_property retried::another_property"
retried+=" retried_ended_twice retried_past_its_limit retried_signalled retried_while_it_shrank"
for what in listed rendered; do
  got=$($what cut-off "$tmp/round.log")
  [ "$got" = "$failed $retried tried_again" ] || fail "a round cut off, $what: $got"
  got=$($what)
  [ "$got" = "$failed still_running still_running_and_leaked tried_again" ] || fail "a round not cut off, $what: $got"
done

# What runs alone find of the retried: one fails again, giving an input; one times out; two had
# no time left; and the rest pass.
cat >"$tmp/rerun-1.xml" <<'XML'
<?xml version="1.0" encoding="UTF-8"?>
<testsuites name="nextest-run" tests="1" skipped="0" failures="1" errors="0">
    <testsuite name="s::it" tests="1" skipped="0" errors="0" failures="1">
        <testcase name="retried::a_property" classname="s::it" time="1.5">
            <failure message="thread 'retried::a_property' panicked at tests/it.rs:2:22" type="test failure with exit code 101"/>
            <system-err>Test failed: no.
minimal failing input: y = 22
	successes: 3
</system-err>
        </testcase>
    </testsuite>
</testsuites>
XML
printf '%s\t%s\t%s\t%s\n' s::it retried::a_property again "$tmp/rerun-1.xml" \
  s::it retried::another_property passed "$tmp/rerun-2.xml" \
  s retried_ended_twice passed "$tmp/rerun-3.xml" \
  s retried_past_its_limit no-input "$tmp/rerun-4.xml" \
  s retried_signalled unrun "$tmp/rerun-5.xml" >"$tmp/reruns.tsv"
kinds=$(python3 -I "$repo/tests/proptest-failures.py" list "$tmp/round.xml" cut-off "$tmp/round.log" | grep '^retry' | sort)
[ "$kinds" = "$(printf 'retry\t%s\t%s\t-p s %s\n' s retried_ended_twice --lib s retried_past_its_limit --lib \
  s retried_signalled --lib s retried_while_it_shrank --lib s::it retried::a_property '--test it' s::it retried::another_property '--test it')" ] || fail "the retried, listed: $kinds"
got=$(rendered cut-off "$tmp/round.log")
[ "$got" = "$failed retried::a_property retried_past_its_limit retried_signalled retried_while_it_shrank tried_again" ] || fail "the retried, run alone: $got"
[ "$(cat "$tmp"/out/failures/1/title)" = "Proptest exploration failed: s::it retried::a_property" ] ||
  fail "the title of its own issue: $(cat "$tmp"/out/failures/1/title)"
grep -qx 'minimal failing input: y = 22' "$tmp/out/failures/1/body.md" || fail "its own issue gives no input"
[ ! -e "$tmp/out/failures/2" ] || fail "a second issue: $(cat "$tmp/out/failures/2/title")"
unconfirmed=$tmp/out/failures/unconfirmed/body.md
grep -q '`retried_past_its_limit`: failed a try before the round was cut off; run again alone, failed giving no input' "$unconfirmed" ||
  fail "the one that timed out alone: $(cat "$unconfirmed")"
grep -q '`retried_signalled`: failed a try before the round was cut off, not run again alone' "$unconfirmed" ||
  fail "the one with no time left: $(cat "$unconfirmed")"
echo "proptest-failures: 11 checks passed"
