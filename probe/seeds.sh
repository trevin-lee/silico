#!/usr/bin/env bash
# Every seed #593, #556, and #570 give, each run alone at its test, as they say to run it.
set -uo pipefail
split=adversarial_sketch_split::any_split_is_refused_or_gated
trim=adversarial_sketch_trim::any_trim_is_refused_or_gated_and_the_same_each_time
saved=adversarial_sketch::hostile_sketches_are_judged_the_same_saved_and_reopened
pixi run cargo nextest run -p silico-core --test all_sketch --no-run 2>&1 | tail -3
while read -r issue seed test; do
  log=$(PROPTEST_RNG_SEED=$seed pixi run cargo nextest run -p silico-core --test all_sketch --retries 0 -E "test(=$test)" 2>&1)
  status=$?
  echo "SEED $1 #$issue $seed: exit $status; $(grep -a -E 'Summary' <<<"$log" | tail -1 | tr -s ' '); $(grep -a -m1 -A1 'assertion failed' <<<"$log" | tail -1 | cut -c1-330)"
done <<LIST
593 15579799598771246348 $split
593 4202200934204962362 $split
556 15180062001437937686 $trim
556 17932005060812418622 $trim
556 3170345739517674168 $trim
556 7320541716841355028 $trim
570 1796255741403309693 $saved
570 17631068663554608583 $saved
570 2831957137583222661 $saved
570 2514764150981681089 $saved
LIST
exit 0
