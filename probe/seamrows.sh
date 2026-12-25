#!/usr/bin/env bash
# Which of SEAMS' results the one-line change moves, and which way.
set -uo pipefail
. probe/build-try.sh
for on in "" A; do echo "=== the seams on '$on'"; SILICO_OCCT_TRY=$on pixi run -- cargo nextest run -p silico-kernel --no-capture --retries 0 -E 'test(probe_the_seams_beside_their_values_by_hand) | test(a_seam_that_meets_the_section_is_cut_as_freecad_cuts_it)' 2>&1 | grep -aE "SEAMROW|^error|Summary|PASS|FAIL|from .* for " | cut -c1-400; done
echo SEAMROWSDONE
