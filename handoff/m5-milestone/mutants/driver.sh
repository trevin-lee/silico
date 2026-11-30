#!/bin/bash
# The M5 milestone mutants, one long run at a time (each at most 12 shards at once, so PR
# gates and PR mutants keep room among GitHub's ~20 hosted jobs): first batch 2's untested
# mutants once run 45963654014 ends, then chunks/c01..c28 (each <= 580 mutants, 32 shards of
# ~18, so none nears the 350-minute cap). Each run's outcome lists land in its chunk's dir.
# Log: driver.log. Main's decision, 2026-11-27: every batch in full.
set -u
D=$HOME/.cache/silico-review/m5-milestone/mutants
R=trevin-lee/silico
REF=c73f38677f5810990429026dd9bdedd6836c6957
BASE=a8b6416c424c7ecfe17627e86219694a4c7b86e2
log() { echo "$(date -u +%FT%TZ) $*" >>"$D/driver.log"; }

wait_run() { # run id -> waits until completed, then downloads its lists into $2
  local id=$1 dir=$2 s
  while :; do
    s=$(gh run view "$id" -R $R --json status --jq .status 2>/dev/null) || s=unknown
    [ "$s" = completed ] && break
    sleep 600
  done
  rm -rf "$dir/mutants"; gh run download "$id" -R $R -n mutants -D "$dir/mutants" >/dev/null 2>&1 || log "run $id: no mutants artifact"
  local c m u t; c=$(grep -c . "$dir/mutants/caught.txt" 2>/dev/null); m=$(grep -c . "$dir/mutants/missed.txt" 2>/dev/null)
  u=$(grep -c . "$dir/mutants/unviable.txt" 2>/dev/null); t=$(grep -c . "$dir/mutants/timeout.txt" 2>/dev/null)
  log "run $id done: caught ${c:-?} missed ${m:-?} timeout ${t:-?} unviable ${u:-?}; $(gh run view "$id" -R $R --json conclusion --jq .conclusion 2>/dev/null)"
}

dispatch() { # dir -> dispatches its chunk, echoes the run id
  local dir=$1 before id n
  n=$(grep -c . "$dir/list"); local shards=$(( (n + 17) / 18 )); [ $shards -gt 32 ] && shards=32; [ $shards -lt 1 ] && shards=1
  before=$(date -u +%FT%TZ)
  gh workflow run mutants.yml -R $R --ref main -f ref=$REF -f base=$BASE -f packages="$(cat "$dir/packages")" \
    -f files="$(cat "$dir/files")" -f re="$(cat "$dir/re")" -f shards=$shards -f long=true >/dev/null 2>>"$D/driver.log" || { log "dispatch $dir failed"; return 1; }
  for _ in $(seq 1 30); do
    sleep 20
    id=$(gh run list -R $R -w mutants.yml -L 10 --json databaseId,createdAt,displayTitle \
      --jq "[.[] | select(.createdAt >= \"$before\" and (.displayTitle | startswith(\"mutants $REF since $BASE\")))] | sort_by(.createdAt) | .[0].databaseId // empty")
    [ -n "$id" ] && { echo "$id"; return 0; }
  done
  log "dispatch $dir: run not found"; return 1
}

# Batch 2's leftovers.
B2=$D/b02
mkdir -p "$B2"
if [ ! -f "$B2/done" ]; then
  wait_run 45963654014 "$B2"
  tr ' ' '\n' <"$D/batch02.files" | grep . >"$B2/files.lst"
  grep -F -f <(sed 's/$/:/' "$B2/files.lst") "$D/all-mutants.txt" | sort >"$B2/all"
  cat "$B2"/mutants/{caught,missed,unviable,timeout}.txt 2>/dev/null | sed 's/ (timed out)$//' | sort -u >"$B2/tested"
  comm -23 "$B2/all" "$B2/tested" >"$B2/untested"
  log "batch 2: $(grep -c . "$B2/all") listed, $(grep -c . "$B2/untested") untested"
  if [ -s "$B2/untested" ]; then
    mkdir -p "$D/chunks/c00"
    cp "$B2/untested" "$D/chunks/c00/list"
    python3 -I - "$D/chunks/c00" <<'EOF'
import re, sys, collections
d = sys.argv[1]
by = collections.OrderedDict()
for n in open(d + '/list'):
    p = n.split(':')
    if len(p) > 2: by.setdefault(p[0], set()).add(int(p[1]))
open(d + '/re', 'w').write('^(' + '|'.join(re.escape(f) + ':(' + '|'.join(map(str, sorted(l))) + '):' for f, l in by.items()) + ')')
open(d + '/files', 'w').write(' '.join(by))
open(d + '/packages', 'w').write(' '.join(sorted({f.split('/')[1] for f in by})))
EOF
  fi
  touch "$B2/done"
fi

for dir in "$D"/chunks/c*; do
  [ -f "$dir/list" ] || continue
  [ -f "$dir/done" ] && continue
  if [ -f "$dir/run" ]; then id=$(cat "$dir/run"); else
    id=$(dispatch "$dir") || { sleep 600; id=$(dispatch "$dir") || exit 1; }
    echo "$id" >"$dir/run"; log "$(basename "$dir"): $(grep -c . "$dir/list") mutants, run $id"
  fi
  wait_run "$id" "$dir"
  touch "$dir/done"
done
log "all chunks done"
