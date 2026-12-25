#!/usr/bin/env bash
# The two-sided sweep, before the change and after it, on one machine.
set -uo pipefail
tests=8572fa7fe9eb1764f84b7a3f63c897a217daecb8 change=a1699f24ff77b9ae26aa41471c981446a5b82b0e
pixi install -e oracle 2>&1 | tail -1
worker=target/debug/silico-kernel-worker
python3 probe/hand.py probe/hand && python3 probe/natural.py probe/natural
ls probe/hand/*.silico >/tmp/hand.list; ls probe/natural/*.silico >/tmp/natural.list
wc -l /tmp/hand.list /tmp/natural.list
echo "FREECAD'S OWN DIRECTIONS"; bash probe/fc.sh probe/fcedges.py 2>&1 | grep -E "FC|Error|Traceback" | head -80
side() {
  echo "=== $1: build"
  pixi run cargo build -p silico-kernel --bins --example two_sided_names 2>&1 | grep -E "^(error|warning: unused)|Finished|-->" | head -40
  echo "=== $1: the tests"
  pixi run cargo nextest run --no-fail-fast -p silico-kernel --test all_naming -E 'test(/two_sided|side_edge_runs/)' 2>&1 | grep -vE "^ +(Compiling|Downloaded|Fresh)" | tail -150
  echo "=== $1: the hand designs"
  target/debug/examples/two_sided_names /tmp/hand.list "/tmp/hand-$1" $worker 1
  echo "=== $1: the oracle"
  pixi run cargo build -p silico-kernel --bin silico-step-worker 2>&1 | tail -1
  pixi run cargo build -p silico-sketch --bin silico-sketch-worker 2>&1 | tail -1
  pixi run cargo run -q -p silico-oracle -- run tests/oracle 2>&1 | tail -40
  echo "=== $1: the digests"
  SILICO_DETERMINISM_RECORD=1 pixi run cargo nextest run -p silico-oracle --test determinism -E 'test(=every_oracle_case_builds_the_same_every_time_and_everywhere)' 2>&1 | tail -4
  cp tests/determinism/oracle-reference.json "/tmp/digests-$1.json"
  git diff -U0 -- tests/determinism/oracle-reference.json
  git checkout -q -- tests/determinism/oracle-reference.json
}
git diff "$tests" "$change" -- crates | git apply -R || { echo "NOT REVERSED"; exit 1; }
git diff --stat
side main
[ -n "${LINUX-}" ] && { echo "=== main: the drawn designs"; date; LAST=1 timeout 55m target/debug/examples/two_sided_names /tmp/natural.list /tmp/natural-main $worker 4; date; ls -la /tmp/natural-main.*; }
git diff "$tests" "$change" -- crates | git apply || { echo "NOT APPLIED"; exit 1; }
git diff --stat -- crates
side new
python3 probe/compare.py /tmp/hand-main /tmp/hand-new
echo "=== the core's tests"
pixi run cargo nextest run --no-fail-fast -p silico-core -E 'test(/sweep|naming|sketch_feature|prism|two_sid/)' 2>&1 | grep -vE "^ +(Compiling|PASS|Downloaded|Fresh)" | tail -60
[ -n "${LINUX-}" ] && { echo "=== new: the drawn designs"; date; LAST=1 timeout 55m target/debug/examples/two_sided_names /tmp/natural.list /tmp/natural-new $worker 4; date; python3 probe/compare.py /tmp/natural-main /tmp/natural-new probe/natural-want.json; }
echo PROBEDONE
