#!/usr/bin/env bash
# The two-sided sweep, before the change and after it, on one machine: which element each name
# names, and whether turning the pieces' ranks round puts each back.
set -uo pipefail
tests=8572fa7fe9eb1764f84b7a3f63c897a217daecb8 change=c5625e32e6bbd1417e5137b25a42891784f415b2
worker=target/debug/silico-kernel-worker; out=$PWD/probe-out; mkdir -p "$out"
python3 probe/hand.py probe/hand && python3 probe/natural.py probe/natural
for s in hand natural natural-later; do ls probe/$s/*.silico >"/tmp/$s.list"; done
echo tests/oracle/sketch-features.silico >/tmp/oracle.list
wc -l /tmp/*.list
rebuild() { # NAME, SILICO_PROBE_TURN
  date; export SILICO_PROBE_TURN="$2"
  target/debug/examples/two_sided_names /tmp/hand.list "/tmp/hand-$1" $worker 1
  LAST=1 timeout 25m target/debug/examples/two_sided_names /tmp/natural.list "/tmp/natural-$1" $worker 4
  LAST=1 timeout 15m target/debug/examples/two_sided_names /tmp/natural-later.list "/tmp/later-$1" $worker 4
  for s in hand natural later; do cat /tmp/$s-$1.? | xz -T4 -3 >"$out/$s-$1.xz"; done
  unset SILICO_PROBE_TURN; date
}
side() {
  echo "=== $1: build"
  pixi run cargo build -p silico-kernel --bins --example two_sided_names 2>&1 | grep -E "^(error|warning: unused)|Finished|-->" | head -40
  echo "=== $1: the tests"
  pixi run cargo nextest run --no-fail-fast -p silico-kernel --test all_naming -E 'test(/two_side|side_edge_runs/)' 2>&1 | grep -E "PASS|FAIL|Summary|panicked|assert" | sort | uniq | head -80
  echo "=== $1: the oracle's precise summaries"
  target/debug/examples/two_sided_names /tmp/oracle.list "/tmp/oracle-$1" $worker 1
  cp "/tmp/oracle-$1.0" "$out/"
  echo "=== $1: every design"
  rebuild "$1" ""
}
compare() { # MAIN OTHER
  for s in hand natural later; do
    w=-; [ $s = natural ] && w=probe/natural-want.json
    echo "=== $s, $1 against $2"; python3 probe/match.py "/tmp/$s-$1" "/tmp/$s-$2" $w "$out/$s-$2" 2>&1 | tail -260
  done
}
# On main's source, but for the probe's own switch, which does nothing there.
git diff "$tests" "$change" -- crates | git apply -R || { echo "NOT REVERSED"; exit 1; }
git diff --stat
side main
git diff "$tests" "$change" -- crates | git apply || { echo "NOT APPLIED"; exit 1; }
git diff --stat -- crates
side new
compare main new
for turn in e ea esa eswa; do rebuild "turn-$turn" $turn; compare main "turn-$turn"; done
echo PROBEDONE
