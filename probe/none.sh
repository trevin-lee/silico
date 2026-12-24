#!/usr/bin/env bash
# The kernel's and the core's tests, and the stress test, with no fuzzy value at all.
set -uo pipefail
pixi run occt >/dev/null 2>&1
pixi install -e oracle >/dev/null 2>&1
export SILICO_PROBE=none PROPTEST_RNG_SEED=20261021
pixi run -- cargo nextest run -p silico-kernel -p silico-core -p silico-cli --no-fail-fast 2>&1 | grep -E '^ *(FAIL|TIMEOUT|SIGABRT|SIGSEGV|Summary|ABORT)|panicked at|error(\[|:)' | cut -c1-400
STRESS_RUNS=1 pixi run stress 2>&1 | tail -40 | cut -c1-400
echo NONEDONE
