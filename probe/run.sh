#!/usr/bin/env bash
# Temporary: what the workflow runs, a word a part, so each can be tried by itself. Everything
# goes to $OUT; scratch to $WORK, a new directory each time one is needed.
#   run.sh build                 the kernel patched and built, its tests, and the C++ tools
#   run.sh documents             every document made: the old yardstick's and the fresh
#   run.sh table MODES SETS      each set of documents, and the pairs and boxes (kernel), the
#                                oracle's cases (oracle), at each setting
#   run.sh helices | slanted | nist | references | stress | suite    the parts by name, below
set -uo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 1
: "${OUT:?}" "${WORK:?}"
mkdir -p "$OUT" "$WORK"

setting() {
  case $1 in
  today) rm -f /tmp/silico-fuzzy-mode ;;
  none) printf 0 >/tmp/silico-fuzzy-mode ;;
  nm*) printf 'n %se-6' "${1#nm}" >/tmp/silico-fuzzy-mode ;;
  *) echo "no setting $1" >&2; exit 2 ;;
  esac
}

build() {
  cp probe/pieces.h crates/silico-kernel/cpp/pieces.h
  git apply probe/check-mode.patch probe/fuzzy-mode.patch || return 1
  cp probe/flush.rs probe/boxes.rs probe/real_parts.rs crates/silico-kernel/tests/
  printf '#[path = "flush.rs"]\nmod flush;\n#[path = "boxes.rs"]\nmod boxes;\n#[path = "real_parts.rs"]\nmod real_parts;\n' >>crates/silico-kernel/tests/all_geometry.rs
  compiled
}

compiled() {
  pixi run -- cargo build -p silico-cli -p silico-kernel -p silico-sketch -p silico-render -p silico-oracle --bins >"$OUT/build.txt" 2>&1 || {
    grep -a '^error\|error:' -A 14 "$OUT/build.txt" | head -120
    return 1
  }
  pixi run -- cargo test -p silico-kernel --test all_geometry --no-run >"$OUT/build-tests.txt" 2>&1 || {
    grep -a '^error\|error:' -A 14 "$OUT/build-tests.txt" | head -120
    return 1
  }
  for tool in slant joints; do
    pixi run -- bash probe/build.sh "$WORK/$tool" "$tool" >"$OUT/build-$tool.txt" 2>&1 || {
      echo "$tool doesn't build"
      grep -a 'error' -A 6 "$OUT/build-$tool.txt" | head -80
      return 1
    }
  done
}

documents() {
  python3 -I probe/flush.py "$WORK/documents"
  python3 -I probe/flush.py "$WORK/ten" ten
  EACH=${FRESH:-40} python3 -I probe/fresh.py "$WORK/fresh" fresh 7101
  EACH=${ORDINARY:-220} python3 -I probe/fresh.py "$WORK/ordinary" ordinary 7102
  for which in documents ten fresh ordinary; do
    cp "$WORK/$which/manifest.json" "$OUT/$which-manifest.json"
  done
}

flags() {
  python3 -I -c 'import json,sys
for l in open(sys.argv[1], errors="replace"):
    try: print(json.loads(l).get("flag", ""))
    except ValueError: pass' "$1" | grep .
}

# checks DIR TO: `silico check` on each document of DIR, and the kernel's log of it.
checks() {
  local said
  rm -rf /tmp/silico-check.log /tmp/silico-flags
  said=$(mktemp -d "$WORK/checks.XXXXXX")
  # shellcheck disable=SC2016
  timeout 1500 xargs -P 4 -I{} bash -c 'timeout 90 target/debug/silico check --json --fresh "$0/$2.silico" >"$1/$2.json" 2>"$1/$2.txt" || true' "$1" "$said" {} \
    <"$1/order.txt" || true
  cat "$said"/*.json >"$2-checks.jsonl"
  cat "$said"/*.txt | sort | uniq -c | sort -rn | head -3 | cut -c1-300
  [ ! -e /tmp/silico-check.log ] || mv /tmp/silico-check.log "$2.jsonl"
}

table() {
  local modes=$1 sets=$2 mode to which
  for mode in $modes; do
    setting "$mode"
    to=$OUT/$mode
    mkdir -p "$to"
    echo "=== $mode $(date +%T)"
    if [[ $sets == *kernel* ]]; then
      # The pairs and the boxes, by their volumes: no log of the kernel's own.
      rm -f /tmp/silico-check-mode
      SILICO_CHECK_LOG=$to/pairs.jsonl SILICO_BOXES_LOG=$to/boxes.jsonl timeout 600 \
        pixi run -- cargo test -p silico-kernel --test all_geometry -- --exact flush::nearly_flush boxes::hostile_boxes_written_down >"$to/pairs.txt" 2>&1 || true
      SILICO_CHECK_LOG=$to/fine.jsonl timeout 900 \
        pixi run -- cargo test -p silico-kernel --test all_geometry -- --exact flush::nearly_flush_by_the_nanometre >"$to/fine.txt" 2>&1 || true
      grep -a -h '^test result\|panicked' -A 1 "$to/pairs.txt" "$to/fine.txt" | head -6
    fi
    if [[ $sets == *oracle* ]]; then
      # The oracle's cases that hold a boolean: not its sketches, their edits, or its measures.
      if [ ! -d "$WORK/cases" ]; then
        mkdir -p "$WORK/cases"
        cp tests/oracle/*.json tests/oracle/*.silico "$WORK/cases/"
        rm "$WORK/cases/sketches.silico"
      fi
      timeout 600 pixi run -- cargo run -q -p silico-oracle -- run "$WORK/cases" >"$to/oracle.txt" 2>&1 || true
      timeout 400 pixi run -- cargo run -q -p silico-oracle -- sweep --count 1000 >"$to/oracle-sweep.txt" 2>&1 || true
      grep -a -h 'cases differ\|more problems\|^silico-oracle' "$to/oracle.txt" "$to/oracle-sweep.txt" | cut -c1-300
      own "$to"
    fi
    printf k >/tmp/silico-check-mode
    for which in ten documents fresh ordinary; do
      [[ " $sets " == *" $which "* ]] || continue
      checks "$WORK/$which" "$to/$which"
      # shellcheck disable=SC2016
      flags "$to/$which.jsonl" | timeout 1200 xargs -r -P 4 -I{} bash -c 'timeout 45 "$0" lines 60 "/tmp/silico-flags/$1" || echo "L {\"flag\":\"$1\",\"error\":\"ended $?\"}"' "$WORK/slant" {} >"$to/$which.lines" 2>/dev/null || true
      if [ "$mode" = today ]; then
        # shellcheck disable=SC2016
        flags "$to/$which.jsonl" | timeout 900 xargs -r -P 4 -I{} bash -c 'timeout 45 "$0" gaps "/tmp/silico-flags/$1" || echo "G {\"flag\":\"$1\",\"error\":\"ended $?\"}"' "$WORK/joints" {} >"$OUT/$which.gaps" 2>/dev/null || true
      fi
      if [ "$which" = fresh ]; then
        grep -a 'thread' "$to/$which.jsonl" >"$to/threads.jsonl" || true
        # shellcheck disable=SC2016
        flags "$to/threads.jsonl" | timeout 600 xargs -r -P 4 -I{} bash -c 'timeout 100 "$0" faulty "/tmp/silico-flags/$1" || echo "Y {\"flag\":\"$1\",\"error\":\"ended $?\"}"' "$WORK/joints" {} >"$to/threads.faulty" 2>/dev/null || true
      fi
      echo "$which: $(wc -l <"$to/$which.jsonl") booleans $(date +%T)"
    done
    rm -rf /tmp/silico-flags
  done
  rm -f /tmp/silico-fuzzy-mode /tmp/silico-check-mode
}

# The repository's own documents: each checked against the fingerprints it holds, written
# again as a save would, and every element's name read.
own() {
  local to=$1 file copies
  copies=$(mktemp -d "$WORK/own.XXXXXX")
  mkdir -p "$to/saved" "$to/repository"
  for file in tests/golden/*.silico crates/silico-core/tests/contract/naming-scheme-*.silico docs/walkthrough/m4-live/bracket.silico tests/oracle/*.silico; do
    timeout 300 target/debug/silico check --json --fresh "$file" >"$to/repository/$(basename "$file" .silico).json" 2>/dev/null || true
    cp "$file" "$copies/"
  done
  timeout 900 python3 -I probe/names.py "$PWD/target/debug/silico" "$copies" "$to/names.jsonl" "$copies"/*.silico || true
  for file in "$copies"/*.silico; do
    timeout 300 target/debug/silico fmt "$file" >/dev/null 2>&1 || true
    cp "$file" "$to/saved/"
  done
  if [ -e "$OUT/today/names.jsonl" ] && [ "$to" != "$OUT/today" ]; then
    python3 -I probe/compare_names.py "$OUT/today/names.jsonl" "$to/names.jsonl" | cut -c1-400
    diff -rq "$OUT/today/saved" "$to/saved" | head -40
  fi
}

# FreeCAD's own test of its fuzzy value: a helix and the cylinder it touches.
helices() {
  "$WORK/joints" pair "$1/cylinder1.brep" "$1/helix1.brep" 0 1e-6 2e-6 5e-6 1e-5 2e-5 5e-5 0.1f 0.5f 0.8f 1f 2f 10f >"$OUT/helix1.txt" 2>&1
  cat "$OUT/helix1.txt"
}

slanted() {
  local file k
  for file in again cases; do
    awk 'NR % 4 == 1' "probe/$file.tsv" >"$WORK/quarter-$file.tsv"
    for k in 0 1 2 3; do
      timeout 700 "$WORK/slant" cases "$WORK/quarter-$file.tsv" $k 4 "${1:-s0ABCD}" >"$OUT/slanted-$file-$k.jsonl" 2>/dev/null &
    done
    wait
  done
  wc -l "$OUT"/slanted-*.jsonl | tail -1
}

# nist MODES DIR: each part's solid (DIR) worked on at each setting, and judged by lines where
# the settings disagree, and in one of ten where they don't.
nist() {
  local modes=$1 mode tests
  tests=$(pixi run -- cargo test -p silico-kernel --test all_geometry --no-run 2>&1 | sed -n 's/.*Executable.*(\(.*\))$/\1/p')
  python3 -I probe/nist.py parts "$2" >"$WORK/parts.txt"
  mkdir -p "$OUT/nist"
  for mode in $modes; do
    setting "$mode"
    printf l >/tmp/silico-check-mode
    mkdir -p "$OUT/nist/$mode"
    echo "=== nist $mode $(date +%T)"
    # shellcheck disable=SC2016
    SLANT_KEEP=1 xargs -P 4 -I{} bash -c 'name=$(basename "$1" .brep); SLANT_PART=$1 SILICO_CHECK_LOG=$2/$name.jsonl timeout 500 pixi run -- "$3" real_parts::worked_on --exact >"$2/$name.txt" 2>&1 || echo "$name ended $?"' \
      _ {} "$OUT/nist/$mode" "$tests" <"$WORK/parts.txt"
  done
  rm -f /tmp/silico-fuzzy-mode /tmp/silico-check-mode
  python3 -I probe/nist.py differ "$OUT/nist" >"$OUT/nist/ask.txt"
  echo "asked by lines: $(wc -l <"$OUT/nist/ask.txt")"
  # shellcheck disable=SC2016
  timeout 1500 xargs -r -P 4 -I{} bash -c 'timeout 100 "$0" lines 100 "/tmp/silico-flags/$1" || echo "L {\"flag\":\"$1\",\"error\":\"ended $?\"}"' "$WORK/slant" {} <"$OUT/nist/ask.txt" >"$OUT/nist/lines.txt" 2>/dev/null || true
  python3 -I probe/nist.py told "$OUT/nist" >"$OUT/nist/told.txt"
  head -80 "$OUT/nist/told.txt" | cut -c1-300
  rm -rf /tmp/silico-flags
}

# The oracle's determinism reference, recorded again at each setting, here alone.
references() {
  local mode held=tests/determinism/oracle-reference.json
  cp "$held" "$WORK/oracle-reference.json"
  for mode in $1; do
    setting "$mode"
    echo "=== references $mode $(date +%T)"
    SILICO_DETERMINISM_RECORD=1 timeout 1500 pixi run -- cargo test -p silico-oracle --test determinism >"$OUT/references-$mode.txt" 2>&1 || true
    grep -a 'test result\|panicked' -A 2 "$OUT/references-$mode.txt" | head -8
    cp "$held" "$OUT/oracle-reference-$mode.json"
    cp "$WORK/oracle-reference.json" "$held"
    python3 -I probe/references.py "$held" "$OUT/oracle-reference-$mode.json" >"$OUT/references-$mode-moved.txt"
    head -30 "$OUT/references-$mode-moved.txt" | cut -c1-300
  done
  rm -f /tmp/silico-fuzzy-mode
}

stress() {
  local mode
  for mode in $1; do
    setting "$mode"
    echo "=== stress $mode $(date +%T)"
    STRESS_RUNS=1 timeout 1500 pixi run stress >"$OUT/stress-$mode.txt" 2>&1 || true
    cp target/occt/stress/run1.json "$OUT/stress-$mode.json" || true
    grep -a -v '^occt' "$OUT/stress-$mode.txt" | tail -12 | cut -c1-300
    python3 -I probe/references.py tests/determinism/stress-reference.json "$OUT/stress-$mode.json" | cut -c1-300 | head -8
  done
  rm -f /tmp/silico-fuzzy-mode
}

# suite MODE OTHERS: the kernel's tests at MODE, then those that fail there at
# each of OTHERS, so what fails with the probe's own patch in, whatever the value, shows.
suite() {
  local mode failed
  setting "$1"
  timeout 900 pixi run -- cargo nextest run -p silico-kernel --no-fail-fast --status-level fail --final-status-level fail \
    -E 'not test(written_down) and not test(nearly_flush) and not test(worked_on)' >"$OUT/suite-$1.txt" 2>&1 || true
  # shellcheck disable=SC2016
  failed=$(sed -n 's/^ *\(FAIL\|TIMEOUT\|SIGABRT\) \[[^]]*\] *\(([^)]*) *\)*[^ ]* \([^ ]*\)$/\3/p' "$OUT/suite-$1.txt" | sort -u | sed 's/.*/test(=&)/' | paste -sd'|' -)
  echo "$1: $(grep -a 'Summary \[' "$OUT/suite-$1.txt" | tail -1)"
  echo "$failed" | tr '|' '\n'
  for mode in $2; do
    setting "$mode"
    timeout 200 pixi run -- cargo nextest run -p silico-kernel --no-fail-fast --status-level fail --final-status-level fail \
      -E "$failed" >"$OUT/suite-$mode.txt" 2>&1 || true
    echo "$mode, of those: $(grep -a 'Summary \[' "$OUT/suite-$mode.txt" | tail -1)"
    sed -n 's/^ *\(FAIL\|TIMEOUT\|SIGABRT\) \[[^]]*\] *\(([^)]*) *\)*[^ ]* \([^ ]*\)$/\3/p' "$OUT/suite-$mode.txt" | sort -u
  done
  rm -f /tmp/silico-fuzzy-mode
}

"$@"
