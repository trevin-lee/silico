#!/usr/bin/env bash
# .github/memory-cap.sh's report (`end`), which a mutants shard runs even when its run is
# cancelled: from the peaks its sampler wrote, in MiB, with the processes it names; and with
# none written (`start` failed, or never ran), that nothing was capped, and success either
# way, since a report must never fail a shard. And its `test`, which starts each test as the
# OOM killer's first choice. (`start` needs root and a cgroup v2 machine: it's proved on a
# hosted runner, PR #658's runs.) Needs bash and awk; no network, no root.
#
#   pixi run test-ci-decisions   (or bash tests/memory-cap-test.sh)
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/silico-memory-cap.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
cap=$repo/.github/memory-cap.sh

fail() {
  echo "memory-cap: $*" >&2
  exit 1
}

passed=0
pass() {
  passed=$((passed + 1))
}

# A job's own names, never this job's: no case reads or removes a real job's cgroup, nor
# writes the job's summary.
export GITHUB_RUN_ID=memory-cap-test-$$ GITHUB_RUN_ATTEMPT=1 RUNNER_NAME="Test runner"
unset GITHUB_STEP_SUMMARY

# No peaks written: nothing was capped, said so, and the report succeeds.
mkdir -p "$tmp/none"
said=$(RUNNER_TEMP=$tmp/none GITHUB_STEP_SUMMARY=$tmp/none/summary bash "$cap" end 2>&1) ||
  fail "with no peaks, it failed: $said"
[ "$said" = "Memory: not capped (the Mutants step's warning says why)" ] ||
  fail "with no peaks, it said: $said"
[ "$(cat "$tmp/none/summary")" = "$said" ] || fail "with no peaks, the summary has: $(cat "$tmp/none/summary")"
pass

# Peaks written: each in MiB (bytes over 1024², rounded down), the process at the shard's
# peak and the largest one named by their command lines, and the processes the cap ended
# unknown where the cgroup can't be read.
mkdir -p "$tmp/peaks"
{
  echo $((4214 * 1048576 + 1048575))
  echo "$((1924 * 1048576)) rustc --crate-name silico_core"
  echo $((13741 * 1048576))
  echo "silico_app-956e31b9 --exact sketch::lines::tests::a_case --nocapture"
} >"$tmp/peaks/memory-cap-peaks"
said=$(RUNNER_TEMP=$tmp/peaks GITHUB_STEP_SUMMARY=$tmp/peaks/summary bash "$cap" end 2>&1) ||
  fail "with peaks, it failed: $said"
expected="Memory (sampled every 2 s): the shard's peak 4214 MiB (anonymous and shared), its largest process then 1924 MiB: rustc --crate-name silico_core
Memory: the largest one process 13741 MiB: silico_app-956e31b9 --exact sketch::lines::tests::a_case --nocapture
Memory: processes the cap ended: unknown"
[ "$said" = "$expected" ] || fail "with peaks, it said:
$said"
[ "$(cat "$tmp/peaks/summary")" = "$expected" ] || fail "with peaks, the summary has: $(cat "$tmp/peaks/summary")"
pass

# A process sampled with no command line (it ended between ps's two reads): its line ends at
# the colon, and the report still succeeds.
mkdir -p "$tmp/bare"
printf '%s\n' $((2 * 1048576)) "$((1048576)) " $((1048576)) "" >"$tmp/bare/memory-cap-peaks"
said=$(RUNNER_TEMP=$tmp/bare bash "$cap" end 2>&1) || fail "with a bare process, it failed: $said"
[ "$(sed -n 1p <<<"$said")" = "Memory (sampled every 2 s): the shard's peak 2 MiB (anonymous and shared), its largest process then 1 MiB: " ] ||
  fail "with a bare process, it said: $said"
pass

# `test` runs its command as the OOM killer's first choice, its arguments as given, and its
# status passed on. (Where there's a /proc: Linux's, as on CI.)
if [ -w /proc/self/oom_score_adj ]; then
  said=$(bash "$cap" test sh -c 'cat /proc/self/oom_score_adj; echo "$1"' sh "an argument") ||
    fail "test failed: $said"
  [ "$said" = "1000
an argument" ] || fail "test ran its command as: $said"
  status=0
  bash "$cap" test sh -c 'exit 7' || status=$?
  [ "$status" -eq 7 ] || fail "test passed on $status, not its command's 7"
  pass
fi

# None of start, test, or end: a usage error, not a report.
status=0
bash "$cap" >/dev/null 2>&1 || status=$?
[ "$status" -eq 2 ] || fail "with no command, it exited $status, not 2"
pass

echo "memory-cap: $passed cases passed"
